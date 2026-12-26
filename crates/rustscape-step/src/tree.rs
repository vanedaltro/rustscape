//! Parts, their names, colours and units, and which part is where in an
//! assembly.

use std::collections::{HashMap, HashSet};

use rustscape_ir::Diagnostic;
use rustscape_multibody::Frame;

use crate::records::{Record, Records, invalid};
use crate::shapes::{SOLIDS, Shapes, Units, moved, unsupported};
use crate::{Limits, Part, Placed, Solid};

/// Items of a shape that have no volume and are not missed.
const QUIET: [&str; 10] = [
    "AXIS2_PLACEMENT_3D",
    "MAPPED_ITEM",
    "CARTESIAN_POINT",
    "GEOMETRIC_CURVE_SET",
    "GEOMETRIC_SET",
    "PLANE",
    "TRIMMED_CURVE",
    "COMPOSITE_CURVE",
    "LINE",
    "CIRCLE",
];

/// How far from a style its colour may be.
const STYLES: usize = 12;

/// The most parts, solids and copies in an assembly.
const PARTS: usize = 100_000;

struct Tree<'a> {
    records: &'a Records<'a>,
    limits: &'a Limits,
    colours: HashMap<u64, [f64; 3]>,
    /// The shapes that belong together, in both directions.
    beside: HashMap<u64, Vec<u64>>,
    parts: Vec<Part>,
    /// The part of each shape that is copied into others.
    copied: HashMap<u64, Option<usize>>,
    solids: HashMap<u64, Solid>,
    /// Which solids each part has, because several shapes may list one.
    listed: HashSet<(usize, u64)>,
    warnings: Vec<Diagnostic>,
}

/// Parts and warnings, in the order of the file.
pub(crate) fn read(
    records: &Records,
    limits: &Limits,
) -> Result<(Vec<Part>, Vec<Diagnostic>), Diagnostic> {
    let mut tree = Tree {
        records,
        limits,
        colours: colours(records),
        beside: HashMap::new(),
        parts: Vec::new(),
        copied: HashMap::new(),
        solids: HashMap::new(),
        listed: HashSet::new(),
        warnings: Vec::new(),
    };
    tree.products()?;
    let Tree { parts, mut warnings, .. } = tree;
    if parts.iter().all(|part| part.solids.is_empty()) {
        let why = "the file has no solid";
        let help = "export the part as a solid, not as surfaces, curves or triangles";
        return Err(match warnings.into_iter().next() {
            Some(first) => Diagnostic { message: format!("{why}: {}", first.message), ..first },
            None => Diagnostic::error("step-unsupported", why).help(help),
        });
    }
    if warnings.len() > 100 {
        let text = format!("{} more warnings of this kind are not shown", warnings.len() - 100);
        let last = Diagnostic::warning("step-unsupported", text);
        warnings.truncate(100);
        warnings.push(last);
    }
    Ok((parts, warnings))
}

impl<'a> Tree<'a> {
    fn products(&mut self) -> Result<(), Diagnostic> {
        let records = self.records;
        // The shapes of each product or place, by what they define.
        let mut shapes: HashMap<u64, Vec<u64>> = HashMap::new();
        let mut definitions: Vec<Record> = Vec::new();
        let mut uses: Vec<Record> = Vec::new();
        let mut places: HashMap<u64, Record> = HashMap::new();
        for own in records.all() {
            match own.name() {
                "SHAPE_DEFINITION_REPRESENTATION" => {
                    let values = own.only();
                    let what = values.record(0)?;
                    if let Ok(definition) = what.only().reference(2) {
                        shapes.entry(definition).or_default().push(values.reference(1)?);
                    }
                }
                "SHAPE_REPRESENTATION_RELATIONSHIP" => {
                    let values = own.only();
                    let (a, b) = (values.reference(2)?, values.reference(3)?);
                    self.beside.entry(a).or_default().push(b);
                    self.beside.entry(b).or_default().push(a);
                }
                "PRODUCT_DEFINITION" | "PRODUCT_DEFINITION_WITH_ASSOCIATED_DOCUMENTS" => {
                    definitions.push(own);
                }
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE" => uses.push(own),
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION" => {
                    let values = own.only();
                    let what = values.record(1)?;
                    if let Ok(used) = what.only().reference(2) {
                        places.insert(used, values.record(0)?);
                    }
                }
                _ => {}
            }
        }
        let owned = definitions.iter().filter_map(|own| shapes.get(&own.number()));
        let owned: HashSet<u64> = owned.flatten().copied().collect();
        let mut known: HashMap<u64, usize> = HashMap::new();
        for own in &definitions {
            let name = self.product(own)?;
            let start = shapes.get(&own.number()).cloned().unwrap_or_default();
            let shapes = self.together(start, &owned);
            known.insert(own.number(), self.parts.len());
            self.parts.push(Part {
                name,
                solids: Vec::new(),
                children: Vec::new(),
                shapes: shapes.clone(),
            });
            let place = self.parts.len() - 1;
            for shape in shapes {
                self.items(place, shape)?;
            }
        }
        for own in uses {
            let values = own.only();
            let above = known.get(&values.reference(3)?);
            let below = known.get(&values.reference(4)?);
            let (Some(above), Some(below)) = (above, below) else {
                return Err(invalid(format!("#{} names a product without a shape", own.number())));
            };
            let frame = if let Some(place) = places.get(&own.number()) {
                self.placement(place, *above, *below)?
            } else {
                let text = format!(
                    "the file does not say where the part `{}` is in `{}`",
                    self.parts[*below].name, self.parts[*above].name
                );
                self.warnings.push(Diagnostic::warning("step-incomplete", text));
                Frame::identity()
            };
            let name = [values.text(1), values.text(0)].into_iter().find(|own| !own.is_empty());
            let name = name.unwrap_or_else(|| self.parts[*below].name.clone());
            self.parts[*above].children.push(Placed { part: *below, name, frame });
        }
        self.check_depth()?;
        self.others()
    }

    /// Solids without a product, as simple programs write them.
    fn others(&mut self) -> Result<(), Diagnostic> {
        for own in self.records.all() {
            if is_shape(&own) && self.lists_solid(&own)? {
                let place = self.parts.len();
                let name = own.only().text(0);
                self.parts.push(Part {
                    name,
                    solids: Vec::new(),
                    children: Vec::new(),
                    shapes: Vec::new(),
                });
                self.items(place, own.number())?;
            }
        }
        for own in self.records.all() {
            if SOLIDS.contains(&own.name()) && !self.solids.contains_key(&own.number()) {
                let text = format!(
                    "the solid #{} belongs to no shape, so its unit of length is not known and it \
                     was left out",
                    own.number()
                );
                self.warnings.push(Diagnostic::warning("step-incomplete", text));
            }
        }
        Ok(())
    }

    fn lists_solid(&self, shape: &Record<'a>) -> Result<bool, Diagnostic> {
        let items = shape.only().records(1)?;
        let new =
            |own: &Record| SOLIDS.contains(&own.name()) && !self.solids.contains_key(&own.number());
        Ok(items.iter().any(new))
    }

    /// No part may contain itself, and assemblies are not very deep.
    fn check_depth(&self) -> Result<(), Diagnostic> {
        let mut waiting: Vec<usize> = vec![0; self.parts.len()];
        for child in self.parts.iter().flat_map(|part| &part.children) {
            waiting[child.part] += 1;
        }
        let mut open: Vec<usize> = (0..waiting.len()).filter(|part| waiting[*part] == 0).collect();
        let mut done = 0;
        while let Some(part) = open.pop() {
            done += 1;
            for child in &self.parts[part].children {
                waiting[child.part] -= 1;
                if waiting[child.part] == 0 {
                    open.push(child.part);
                }
            }
        }
        if done == self.parts.len() {
            return Ok(());
        }
        let own = waiting.iter().position(|count| *count > 0).unwrap_or(0);
        Err(invalid(format!("the part `{}` contains itself", self.parts[own].name)))
    }

    /// All shapes that belong to the same part as these, without those that are
    /// `owned` by other parts.
    fn together(&self, start: Vec<u64>, owned: &HashSet<u64>) -> Vec<u64> {
        let mut seen: HashSet<u64> = HashSet::new();
        let mut found = Vec::new();
        let mut open = start;
        open.reverse();
        while let Some(own) = open.pop() {
            if seen.insert(own) {
                found.push(own);
                let beside = self.beside.get(&own).into_iter().flatten().rev();
                open.extend(beside.filter(|own| !owned.contains(own)));
            }
        }
        found
    }

    fn product(&self, definition: &Record<'a>) -> Result<String, Diagnostic> {
        let formation = definition.only().record(2)?;
        let product = formation.only().record(2)?;
        let values = product.only();
        let names = [values.text(1), values.text(0)];
        let own = names.into_iter().find(|own| !own.trim().is_empty());
        Ok(own.unwrap_or_else(|| format!("part {}", self.parts.len() + 1)))
    }

    /// Reads what a shape consists of.
    fn items(&mut self, part: usize, shape: u64) -> Result<(), Diagnostic> {
        let record = self.records.get(shape)?;
        // Shapes of several kinds at once have their items in the first.
        let values = record.part("REPRESENTATION").unwrap_or(record.only());
        let mut units = None;
        for item in values.records(1)? {
            let mut need = || {
                if let Some(own) = units {
                    Ok(own)
                } else {
                    let own = self.units(&values.record(2)?);
                    own.inspect(|own| units = Some(*own))
                }
            };
            if SOLIDS.contains(&item.name()) {
                let shapes = Shapes { units: need()? };
                let own = self.solid(&item, &shapes, part)?;
                if self.listed.insert((part, item.number())) {
                    self.parts[part].solids.push(own);
                }
            } else if item.is("MAPPED_ITEM") {
                let shapes = Shapes { units: need()? };
                self.copy(part, &item, &shapes)?;
            } else if !QUIET.contains(&item.name()) && !item.name().ends_with("CURVE") {
                let own = unsupported(
                    &item,
                    &format!("a shape of the part `{}`,", self.parts[part].name),
                );
                let text = format!("{}, and was left out", own.message);
                if self.warnings.len() < 100_000 {
                    self.warnings.push(Diagnostic::warning("step-unsupported", text));
                }
            }
        }
        Ok(())
    }

    fn solid(
        &mut self,
        item: &Record<'a>,
        shapes: &Shapes,
        part: usize,
    ) -> Result<Solid, Diagnostic> {
        if let Some(known) = self.solids.get(&item.number()) {
            return Ok(known.clone());
        }
        let part = &self.parts[part].name;
        let name = item.only().text(0);
        let name = if name.trim().is_empty() || name == "NONE" { part.clone() } else { name };
        let body = shapes.solid(item);
        let mut body = body.map_err(|own| Diagnostic {
            message: format!("the solid `{name}` of the part `{part}`: {}", own.message),
            ..own
        })?;
        let colour = self.colours.get(&item.number()).copied();
        for face in &mut body.faces {
            face.colour = self.colours.get(&face.number).copied().or(colour);
        }
        let own = Solid::new(name, colour, body, self.limits.work);
        self.solids.insert(item.number(), own.clone());
        Ok(own)
    }

    /// Adds a copy of another shape.
    fn copy(&mut self, part: usize, item: &Record<'a>, shapes: &Shapes) -> Result<(), Diagnostic> {
        let values = item.only();
        let source = values.record(1)?;
        let (origin, shape) = (source.only().record(0)?, source.only().record(1)?);
        let own = match self.copied.get(&shape.number()) {
            Some(Some(own)) => *own,
            Some(None) => {
                return Err(invalid(format!("the shape #{} contains itself", shape.number())));
            }
            None => {
                // Views and drawings are copied in the same way.
                if !is_shape(&shape) || !has_solid(&shape)? {
                    return Ok(());
                }
                if self.copied.len() > 60 {
                    return Err(invalid("too many shapes are copied into each other"));
                }
                self.copied.insert(shape.number(), None);
                let own = self.parts.len();
                let name = Some(shape.only().text(0)).filter(|own| !own.is_empty());
                let name = name.unwrap_or_else(|| self.parts[part].name.clone());
                self.parts.push(Part {
                    name,
                    solids: Vec::new(),
                    children: Vec::new(),
                    shapes: Vec::new(),
                });
                self.items(own, shape.number())?;
                self.copied.insert(shape.number(), Some(own));
                own
            }
        };
        if !origin.is("AXIS2_PLACEMENT_3D") {
            return Err(unsupported(&origin, "the place of a copy"));
        }
        let frame = moved(&shapes.axes(&origin)?, &shapes.operator(&values.record(2)?)?);
        let name = Some(values.text(0)).filter(|own| !own.is_empty());
        let name = name.unwrap_or_else(|| self.parts[own].name.clone());
        self.parts[part].children.push(Placed { part: own, name, frame });
        Ok(())
    }

    /// Where a part is in another one.
    fn placement(
        &self,
        place: &Record<'a>,
        above: usize,
        below: usize,
    ) -> Result<Frame, Diagnostic> {
        let Some(values) = place.part("REPRESENTATION_RELATIONSHIP") else {
            return Err(unsupported(place, "the place of a part"));
        };
        let Some(change) = place.part("REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION") else {
            return Err(unsupported(place, "the place of a part"));
        };
        let change = change.record(0)?;
        let shapes = [values.record(2)?, values.record(3)?];
        // Usually the shape of the part is first, but some programs exchange
        // them.
        let has = |part: usize, shape: &Record| self.parts[part].shapes.contains(&shape.number());
        let back = has(above, &shapes[0]) && has(below, &shapes[1]) && !has(below, &shapes[0]);
        let units = |own: &Record<'a>| -> Result<Shapes, Diagnostic> {
            let values = own.part("REPRESENTATION").unwrap_or(own.only());
            Ok(Shapes { units: self.units(&values.record(2)?)? })
        };
        let units = [units(&shapes[0])?, units(&shapes[1])?];
        let frame = if change.is("ITEM_DEFINED_TRANSFORMATION") {
            let values = change.only();
            let (from, to) = (values.record(2)?, values.record(3)?);
            moved(&units[0].axes(&from)?, &units[1].axes(&to)?)
        } else {
            crate::shapes::frame(&units[1].operator(&change)?)
        };
        Ok(if back { frame.inverse() } else { frame })
    }

    /// The units of a shape, from its context.
    fn units(&self, context: &Record<'a>) -> Result<Units, Diagnostic> {
        let mut length = self.limits.length_unit;
        let mut angle = 1.0;
        if let Some(values) = context.part("GLOBAL_UNIT_ASSIGNED_CONTEXT") {
            for unit in values.records(0)? {
                if unit.is("LENGTH_UNIT") && self.limits.length_unit.is_none() {
                    length = Some(size(&unit, 0)?);
                } else if unit.is("PLANE_ANGLE_UNIT") {
                    angle = size(&unit, 0)?;
                }
            }
        }
        let length = length.ok_or_else(|| {
            let text =
                format!("the file does not say the unit of length (in #{})", context.number());
            Diagnostic::error("step-incomplete", text)
                .help("give it as `length_unit` in m, such as 0.001")
        })?;
        let mut near = 1e-7;
        if let Some(values) = context.part("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT") {
            for own in values.records(0)? {
                let values = own.only();
                if own.is("UNCERTAINTY_MEASURE_WITH_UNIT") && values.record(1)?.is("LENGTH_UNIT") {
                    near = values.real(0)? * length;
                }
            }
        }
        Ok(Units { length, angle, near })
    }
}

/// Whether it is a list of items that may be solids.
fn is_shape(record: &Record) -> bool {
    let name = record.name();
    name.ends_with("SHAPE_REPRESENTATION") && name != "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION"
}

/// How many m or rad a unit is.
fn size(unit: &Record, depth: usize) -> Result<f64, Diagnostic> {
    let wrong = |why: &str| invalid(format!("the unit #{} {why}", unit.number()));
    if let Some(values) = unit.part("SI_UNIT") {
        let prefix = match values.word(0) {
            None => 1.0,
            Some("KILO") => 1e3,
            Some("HECTO") => 1e2,
            Some("DECA") => 1e1,
            Some("DECI") => 1e-1,
            Some("CENTI") => 1e-2,
            Some("MILLI") => 1e-3,
            Some("MICRO") => 1e-6,
            Some("NANO") => 1e-9,
            Some(_) => return Err(wrong("has an unknown prefix")),
        };
        return match values.word(1) {
            Some("METRE" | "RADIAN") => Ok(prefix),
            _ => Err(wrong("is neither metre nor radian")),
        };
    }
    let Some(values) = unit.part("CONVERSION_BASED_UNIT") else {
        return Err(wrong("has no size"));
    };
    if depth > 4 {
        return Err(wrong("refers to too many others"));
    }
    let measure = values.record(1)?;
    let values = measure.part("MEASURE_WITH_UNIT").unwrap_or(measure.only());
    let own = values.real(0)? * size(&values.record(1)?, depth + 1)?;
    if own > 1e-12 && own < 1e12 { Ok(own) } else { Err(wrong("has an impossible size")) }
}

/// Whether a shape or one that it uses has a solid.
fn has_solid(shape: &Record) -> Result<bool, Diagnostic> {
    let mut open = vec![(*shape, 0)];
    let mut seen = HashSet::new();
    while let Some((own, depth)) = open.pop() {
        if depth > 30 || seen.len() > PARTS || !seen.insert(own.number()) {
            continue;
        }
        for item in own.only().records(1)? {
            if SOLIDS.contains(&item.name()) {
                return Ok(true);
            }
            if item.is("MAPPED_ITEM") {
                let source = item.only().record(1)?;
                open.push((source.only().record(1)?, depth + 1));
            }
        }
    }
    Ok(false)
}

/// The colours of solids and faces.
fn colours(records: &Records) -> HashMap<u64, [f64; 3]> {
    let mut found = HashMap::new();
    for style in records.all() {
        if !style.is("STYLED_ITEM") && !style.is("OVER_RIDING_STYLED_ITEM") {
            continue;
        }
        let values = style.part("STYLED_ITEM").unwrap_or(style.only());
        // The name comes first, except where it stands apart.
        let first = usize::from(!style.names().contains('+'));
        let (Ok(styles), Ok(item)) = (values.records(first), values.reference(first + 1)) else {
            continue;
        };
        if let Some(colour) = styles.iter().find_map(|own| colour(records, own)) {
            found.insert(item, colour);
        }
    }
    found
}

/// The first colour of a surface that a style names.
fn colour(records: &Records, style: &Record) -> Option<[f64; 3]> {
    let mut open = vec![(*style, 0)];
    let mut steps = 0;
    while let Some((own, depth)) = open.pop() {
        steps += 1;
        if steps > 200 {
            return None;
        }
        match own.name() {
            "COLOUR_RGB" => {
                let values = own.only();
                let part = |k: usize| values.real(k).map(|x| x.clamp(0.0, 1.0));
                return Some([part(1).ok()?, part(2).ok()?, part(3).ok()?]);
            }
            "DRAUGHTING_PRE_DEFINED_COLOUR" => {
                return Some(match own.only().text(0).as_str() {
                    "red" => [1.0, 0.0, 0.0],
                    "green" => [0.0, 1.0, 0.0],
                    "blue" => [0.0, 0.0, 1.0],
                    "yellow" => [1.0, 1.0, 0.0],
                    "magenta" => [1.0, 0.0, 1.0],
                    "cyan" => [0.0, 1.0, 1.0],
                    "black" => [0.0; 3],
                    "white" => [1.0; 3],
                    _ => return None,
                });
            }
            "CURVE_STYLE" | "POINT_STYLE" | "SURFACE_STYLE_BOUNDARY" => continue,
            _ => {}
        }
        if depth < STYLES {
            let inner = own.references().into_iter().rev();
            open.extend(inner.filter_map(|k| records.get(k).ok()).map(|own| (own, depth + 1)));
        }
    }
    None
}
