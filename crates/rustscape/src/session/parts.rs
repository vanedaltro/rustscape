//! Subcircuits of netlists as components for model files, and with models as
//! modules for programs in Verilog.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use rustscape_ir::{
    Constant, ConstantKind, ForeignParameter, ForeignPort, Guest, Host, Interface, Made, NodeId,
    NodeRef, Order,
};

use super::foreign::foreign;
use super::netlist::Netlist;
use crate::language::model::{Supplied, Supplier, Supply};
use crate::spice::{self, Options};
use crate::units::Unit;
use crate::{ComponentId, Diagnostic, DomainId, Library};

/// How many bytes of a file are searched for definitions. No netlist can be
/// longer.
const LONGEST: u64 = 16 << 20;

/// Reads netlists with the same options.
#[derive(Debug)]
pub(super) struct Netlists(pub Options);

/// A netlist with its subcircuits, by their names in Scape.
#[derive(Debug)]
struct File {
    netlist: spice::Netlist,
    names: BTreeMap<String, String>,
}

impl Supplier for Netlists {
    fn reads(&self, path: &Path) -> bool {
        Netlist::is_netlist(path)
    }

    fn open(&self, path: &Path) -> Result<Vec<Supplied>, Vec<Diagnostic>> {
        // Other programs use some of these endings too, and most netlists of
        // whole circuits have nothing to offer. Neither may prevent the use of
        // the models next to them. What cannot be read is reported below.
        if std::fs::File::open(path).is_ok_and(|file| !defines(file)) {
            return Ok(Vec::new());
        }
        foreign().map_err(|error| vec![error])?;
        spice::Netlist::open(path, &self.0).map(supplied)
    }

    fn parse(&self, name: &str, text: &str) -> Result<Vec<Supplied>, Vec<Diagnostic>> {
        foreign().map_err(|error| vec![error])?;
        spice::Netlist::parse(name, text, &self.0).map(supplied)
    }
}

/// Whether a file has lines that define subcircuits or include other files.
/// Stops after more than any netlist may have.
fn defines(file: std::fs::File) -> bool {
    let mut reader = BufReader::new(file.take(LONGEST));
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) => return false,
            Err(_) => return true,
            Ok(_) => {}
        }
        let begins = |word: &&[u8]| {
            let start = line.trim_ascii_start().get(..word.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(word))
        };
        if [&b".subckt"[..], b".macro", b".inc", b".lib"].iter().any(begins) {
            return true;
        }
    }
}

fn supplied(netlist: spice::Netlist) -> Vec<Supplied> {
    let list = netlist.interfaces();
    let names = list.iter().map(|own| (own.ident.clone(), own.name.clone())).collect();
    let source: Arc<dyn Supply> = Arc::new(File { netlist, names });
    let supplied = |own: spice::Interface| Supplied {
        name: own.ident,
        nodes: own.pins,
        parameters: own.parameters,
        origin: own.origin,
        source: Arc::clone(&source),
    };
    list.into_iter().map(supplied).collect()
}

impl Supply for File {
    fn build(
        &self,
        library: &mut Library,
        network: DomainId,
        name: &str,
        values: &BTreeMap<String, f64>,
    ) -> Result<(ComponentId, Vec<Diagnostic>), Vec<Diagnostic>> {
        let name = self.names.get(name).map_or(name, String::as_str);
        let made = self.netlist.subcircuit(library, network, name, values)?;
        let read = self.netlist.warnings().iter().cloned();
        Ok((made.component, read.chain(made.warnings).collect()))
    }

    fn explain(&self, message: Diagnostic) -> Diagnostic {
        self.netlist.explain(message)
    }
}

/// The domain of all pins.
const ELECTRICAL: &str = "foundation.electrical.electrical";

/// What netlists define, for modules in Verilog: subcircuits and models of
/// files that were named, and the devices that Annex E of the manual lets a
/// program use without a model.
#[derive(Debug, Default)]
pub(super) struct Circuits {
    options: Options,
    files: Vec<PathBuf>,
    texts: Vec<(String, String)>,
    opened: OnceLock<Result<Vec<spice::Netlist>, Vec<Diagnostic>>>,
}

/// What programs in Verilog can use besides their own modules, for hosts that
/// read them with [`verilog::Project::circuits`](crate::verilog::Project::circuits):
/// the devices `diode`, `bjt`, `mosfet` and `jfet`, and the subcircuits and models
/// of all netlists among some files. A [`Project`](super::Project) does this for
/// its own programs.
#[must_use]
pub fn circuits(files: &[PathBuf], options: &Options) -> Arc<dyn Guest> {
    Arc::new(Circuits::new(options.clone(), files.iter(), &[]))
}

impl Circuits {
    /// The netlists among files and texts.
    pub fn new<'p>(
        options: Options,
        files: impl Iterator<Item = &'p PathBuf>,
        texts: &[(String, String)],
    ) -> Self {
        let files = files.filter(|path| Netlist::is_netlist(path) && !path.is_dir());
        let texts = texts.iter().filter(|(name, _)| Netlist::is_netlist(Path::new(name)));
        Self {
            options,
            files: files.cloned().collect(),
            texts: texts.cloned().collect(),
            opened: OnceLock::new(),
        }
    }

    fn netlists(&self) -> Result<&[spice::Netlist], Vec<Diagnostic>> {
        let read = || {
            let files = self.files.iter().map(|path| spice::Netlist::open(path, &self.options));
            let texts = self.texts.iter();
            let texts = texts.map(|(name, text)| spice::Netlist::parse(name, text, &self.options));
            files.chain(texts).collect()
        };
        self.opened.get_or_init(read).as_deref().map_err(Clone::clone)
    }
}

fn described(own: spice::Interface) -> Interface {
    let port = |name: String| ForeignPort { name, width: None, origin: own.origin.clone() };
    let parameter = |(name, value): (String, Option<f64>)| ForeignParameter {
        name,
        kind: ConstantKind::Number,
        dims: Vec::new(),
        unit: None,
        // The value of one that is not given depends on the others.
        values: vec![Constant::Number(value.unwrap_or(f64::NAN))],
        origin: own.origin.clone(),
    };
    Interface {
        name: own.name,
        ports: own.pins.into_iter().map(port).collect(),
        parameters: own.parameters.into_iter().map(parameter).collect(),
        origin: own.origin.clone(),
    }
}

impl Guest for Circuits {
    fn interfaces(&self) -> Result<Vec<Interface>, Vec<Diagnostic>> {
        let mut result = Vec::new();
        for netlist in self.netlists()? {
            let all = netlist.interfaces().into_iter().chain(netlist.models());
            result.extend(all.map(described));
        }
        result.extend(spice::primitives().into_iter().map(described));
        Ok(result)
    }

    fn make(&self, order: &Order, host: &mut dyn Host) -> Result<Made, Vec<Diagnostic>> {
        let wrong = |code, text: String| vec![Diagnostic::error(code, text)];
        let Some(domain) = host.domain(ELECTRICAL)? else {
            return Err(wrong("no-domain", format!("there is no domain `{ELECTRICAL}`")));
        };
        let mut values = BTreeMap::new();
        for given in &order.parameters {
            let [Constant::Number(value)] = given.values[..] else {
                let text = format!("the parameter `{}` of a netlist is one number", given.name);
                return Err(wrong("invalid-value", text));
            };
            values.insert(given.name.clone(), value);
        }
        let library = host.library();
        let same = |own: &spice::Interface| own.name.eq_ignore_ascii_case(&order.name);
        for netlist in self.netlists()? {
            let found = netlist.interfaces().into_iter().find(same);
            let (interface, made) = if let Some(own) = found {
                let made = netlist.subcircuit(library, domain, &own.name, &values)?;
                (own, made)
            } else if let Some(own) = netlist.models().into_iter().find(same) {
                let made = netlist.device(library, domain, &own.name, &values, &order.open)?;
                (own, made)
            } else {
                continue;
            };
            let read = netlist.warnings().iter().cloned();
            let warnings = read.chain(made.warnings).collect();
            return Ok(joined(library, made.component, interface, (&values, warnings)));
        }
        let Some(own) = spice::primitives().into_iter().find(same) else {
            return Err(wrong("unknown-name", format!("no netlist has a part `{}`", order.name)));
        };
        let made = spice::primitive(library, domain, &own.name, &values, &order.open)?;
        Ok(joined(library, made.component, own, (&values, made.warnings)))
    }

    fn check(&self, _: &mut dyn Host) -> Vec<Diagnostic> {
        self.netlists().err().unwrap_or_default()
    }

    fn with_line(&self, message: Diagnostic) -> Diagnostic {
        let netlists = self.netlists().unwrap_or_default();
        netlists.iter().fold(message, |message, own| own.explain(message))
    }
}

/// The component of a part with the pins that it has.
fn joined(
    library: &Library,
    component: ComponentId,
    interface: spice::Interface,
    (values, warnings): (&BTreeMap<String, f64>, Vec<Diagnostic>),
) -> Made {
    let whole = library.component(component);
    let own = &whole.nodes;
    let node = |pin: &String| {
        let position = own.iter().position(|node| node.name == *pin);
        let id = position.and_then(|own| u32::try_from(own).ok()).map(NodeId::from_index);
        id.map(|node| NodeRef { node, member: None }).into_iter().collect()
    };
    let nodes = interface.pins.iter().map(node).collect();
    let interface = described(interface);
    let has = |name: &str| whole.parameters.iter().any(|own| own.name == name);
    let settings = values.iter().filter(|(name, _)| has(name));
    let settings = settings.map(|(name, value)| (name.clone(), *value, Unit::one())).collect();
    Made { component, nodes, interface, settings, warnings }
}
