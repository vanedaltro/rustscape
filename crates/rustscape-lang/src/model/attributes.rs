//! Attributes in the header of a section or definition.

use rustscape_ir::{Diagnostic, EnergyKind, FlowEnergy, Severity};

use super::index::SourceFile;
use crate::spelling::closest;
use crate::syntax::Profile;
use crate::syntax::ast::{Attribute, Expr, ExprKind, MemberClass};

/// Which files may refer to a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Access {
    /// Only the component itself.
    Private,
    /// Also components that extend it.
    Protected,
    /// Also components that contain it.
    Public,
}

/// What the user of a finished model may do with a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum External {
    Modify,
    Observe,
    None,
}

/// The attributes of the members in a section.
#[allow(clippy::struct_excessive_bools)] // One for each attribute of the language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Attributes {
    pub access: Access,
    pub external: Option<External>,
    /// Through variable of a domain.
    pub balancing: bool,
    /// Changes only at events.
    pub event: bool,
    pub hidden: bool,
    /// Keeps domain parameters of its nodes apart.
    pub blocks: bool,
    /// Equations that hold only at the start.
    pub initial: bool,
    /// Temperatures given for it are differences.
    pub relative: bool,
    /// It takes values in any unit, not only in that of its default.
    pub any_unit: bool,
    /// What it says about the energy of the component.
    pub energy: Option<EnergyKind>,
    /// What a domain says about how its flows carry energy.
    pub carries: Option<FlowEnergy>,
}

impl Attributes {
    pub const NONE: Self = Self {
        access: Access::Public,
        external: None,
        balancing: false,
        event: false,
        hidden: false,
        blocks: false,
        initial: false,
        relative: false,
        any_unit: false,
        energy: None,
        carries: None,
    };

    /// What the user of a model may do, if nothing else is said.
    pub fn external(self) -> External {
        match (self.external, self.access) {
            (Some(external), _) => external,
            (None, Access::Public) => External::Modify,
            (None, _) => External::Observe,
        }
    }
}

/// Where attributes are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Component,
    Domain,
    Members(MemberClass),
    /// Members of a domain.
    DomainMembers(MemberClass),
    Equations,
    ModeCharts,
    /// Sections that take none.
    Other,
}

impl Place {
    /// The attributes that may be used here.
    fn allowed(self) -> &'static [&'static str] {
        const VISIBLE: &str = "ExternalAccess";
        match self {
            Self::Component => &["Hidden", "Propagation", "CompileReuse"],
            Self::Domain => &["Hidden"],
            Self::Members(MemberClass::Parameters) => {
                &["Access", VISIBLE, "Conversion", "Size", "Unit", "MATLABEvaluation"]
            }
            Self::Members(MemberClass::Variables) => &["Access", VISIBLE, "Event", "Conversion"],
            Self::Members(MemberClass::Inputs | MemberClass::Outputs) => {
                &["Access", VISIBLE, "Conversion"]
            }
            Self::Members(MemberClass::Intermediates) => &["Access", VISIBLE, "Energy"],
            Self::Members(_)
            | Self::DomainMembers(MemberClass::Intermediates)
            | Self::ModeCharts => &["Access", VISIBLE],
            Self::DomainMembers(MemberClass::Variables) => &["Balancing", "Energy"],
            Self::DomainMembers(MemberClass::Parameters) => &["Size"],
            Self::DomainMembers(_) | Self::Other => &[],
            Self::Equations => &["Initial"],
        }
    }
}

/// The word that an attribute is set to: `modify`, `true`, `'compiletime'`.
fn word(value: &Expr) -> Option<&str> {
    match &value.kind {
        ExprKind::Name(name) => Some(name),
        ExprKind::Text(text) => Some(text),
        _ => None,
    }
}

/// Reads attributes. Mistakes are added to `found`; the rest still counts.
pub(super) fn read(
    file: &SourceFile,
    attributes: &[Attribute],
    place: Place,
    found: &mut Vec<Diagnostic>,
) -> Attributes {
    let mut result = Attributes::NONE;
    for attribute in attributes {
        let name = attribute.name.text.as_str();
        if !place.allowed().contains(&name) {
            let message = format!("`{name}` is not an attribute that can be used here");
            let error = file.error("unknown-attribute", attribute.name.span, message, "used here");
            found.push(match (closest(name, place.allowed().iter().copied()), place.allowed()) {
                (Some(near), _) => error.help(format!("did you mean `{near}`?")),
                (None, []) => error.help("this section has no attributes"),
                (None, allowed) => error.help(format!("possible here: {}", allowed.join(", "))),
            });
            continue;
        }
        let native = match name {
            "Unit" => Some("parameters with any unit cannot be declared in `.ssc` files"),
            "Energy" => Some("statements about energy cannot be made in `.ssc` files"),
            _ => None,
        };
        if let Some(message) = native.filter(|_| file.parse.profile() == Profile::Compatible) {
            let error = file.error("scape-only", attribute.span, message, "is a feature of Scape");
            found.push(error.help("rename the file to `.scape`"));
            continue;
        }
        let value = word(&attribute.value);
        let expected = match (name, place) {
            ("Energy", Place::DomainMembers(_)) => {
                carried(value).map(|energy| result.carries = Some(energy))
            }
            _ => set(&mut result, name, value),
        };
        if let Err(expected) = expected {
            let message = format!("`{name}` must be {expected}");
            let text = file.parse.text(attribute.value.span);
            let label = format!("is `{text}`");
            found.push(file.error("invalid-attribute", attribute.value.span, message, label));
        }
        if matches!(name, "CompileReuse" | "MATLABEvaluation" | "Size") {
            let message = format!("`{name}` has no effect");
            let mut note = file.error(
                "no-effect",
                attribute.span,
                message,
                if name == "Size" { "sizes may always change" } else { "results are the same" },
            );
            note.severity = Severity::Note;
            found.push(note);
        }
    }
    if result.carries.is_some() && !result.balancing {
        let message = "only a flow can say how it carries energy";
        let attribute = attributes.iter().find(|a| a.name.text == "Energy");
        let span = attribute.map_or_else(Default::default, |a| a.span);
        let error = file.error("misplaced", span, message, "is no section of flows");
        found.push(error.help("add `Balancing = true`, or remove `Energy`"));
    }
    if result.external == Some(External::Modify) && result.access != Access::Public {
        let message = "members that are not public cannot be modified from outside";
        let attribute = attributes.iter().find(|a| a.name.text == "ExternalAccess");
        if let Some(attribute) = attribute {
            let mut warning =
                file.error("no-effect", attribute.span, message, "is treated as `observe`");
            warning.severity = Severity::Warning;
            found.push(warning);
        }
        result.external = Some(External::Observe);
    }
    result
}

/// How the flows of a domain carry energy.
fn carried(value: Option<&str>) -> Result<FlowEnergy, &'static str> {
    match value {
        Some("power") => Ok(FlowEnergy::Power),
        Some("product") => Ok(FlowEnergy::Product),
        Some("rate") => Ok(FlowEnergy::Rate),
        Some("none") => Ok(FlowEnergy::Nothing),
        _ => Err("`power`, `product`, `rate` or `none`"),
    }
}

/// Sets one attribute, or tells what values it can have.
fn set(result: &mut Attributes, name: &str, value: Option<&str>) -> Result<(), &'static str> {
    let truth = match value {
        Some("true") => Ok(true),
        Some("false") => Ok(false),
        _ => Err("`true` or `false`"),
    };
    match name {
        "Access" => {
            result.access = match value {
                Some("public") => Access::Public,
                Some("protected") => Access::Protected,
                Some("private") => Access::Private,
                _ => return Err("`public`, `protected` or `private`"),
            }
        }
        "ExternalAccess" => {
            result.external = Some(external(value).ok_or("`modify`, `observe` or `none`")?);
        }
        "Propagation" => {
            result.blocks = match value {
                Some("propagates") => false,
                Some("blocks") => true,
                _ => return Err("`propagates` or `blocks`"),
            }
        }
        "Conversion" => {
            result.relative = match value {
                Some("absolute") => false,
                Some("relative") => true,
                _ => return Err("`absolute` or `relative`"),
            }
        }
        "Unit" => {
            result.any_unit = match value {
                Some("any") => true,
                _ => return Err("`any`"),
            }
        }
        "Energy" => {
            result.energy = match value {
                Some("stored") => Some(EnergyKind::Stored),
                Some("lost") => Some(EnergyKind::Lost),
                _ => return Err("`stored` or `lost`"),
            }
        }
        "Hidden" => result.hidden = truth?,
        "Balancing" => result.balancing = truth?,
        "Event" => result.event = truth?,
        "Initial" => result.initial = truth?,
        _ => {}
    }
    Ok(())
}

/// A value of `ExternalAccess`.
pub(super) fn external(value: Option<&str>) -> Option<External> {
    match value {
        Some("modify") => Some(External::Modify),
        Some("observe") => Some(External::Observe),
        Some("none") => Some(External::None),
        _ => None,
    }
}

/// The value of an `ExternalAccess` setting in an annotation.
pub(super) fn external_setting(attribute: &Attribute) -> Option<External> {
    external(word(&attribute.value))
}
