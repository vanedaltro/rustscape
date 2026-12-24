//! Subcircuits of netlists as components for model files.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::sync::Arc;

use super::netlist::Netlist;
use crate::language::model::{Supplied, Supplier, Supply};
use crate::spice::{self, Options};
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
        spice::Netlist::open(path, &self.0).map(supplied)
    }

    fn parse(&self, name: &str, text: &str) -> Result<Vec<Supplied>, Vec<Diagnostic>> {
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
        if [&b".subckt"[..], b".macro", b".inc", b".lib"].iter().any(|word| begins(word)) {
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
