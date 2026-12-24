//! The tasks and functions of the simulator, and what arguments they take.

use super::expression::MathFunction;
use super::value::Type;

/// A parameter that every instance has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemParameter {
    /// `$mfactor`: how many equal devices are in parallel.
    Multiplicity,
    /// `$xposition` in metres.
    XPosition,
    /// `$yposition` in metres.
    YPosition,
    /// `$angle` in degrees.
    Angle,
    /// `$hflip`: 1 or -1.
    HorizontalFlip,
    /// `$vflip`: 1 or -1.
    VerticalFlip,
}

impl SystemParameter {
    /// All of them, in the order of [`SystemValues`].
    pub const ALL: [Self; 6] = [
        Self::Multiplicity,
        Self::XPosition,
        Self::YPosition,
        Self::Angle,
        Self::HorizontalFlip,
        Self::VerticalFlip,
    ];

    /// The name in the program.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Multiplicity => "$mfactor",
            Self::XPosition => "$xposition",
            Self::YPosition => "$yposition",
            Self::Angle => "$angle",
            Self::HorizontalFlip => "$hflip",
            Self::VerticalFlip => "$vflip",
        }
    }

    pub(crate) fn find(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|parameter| parameter.name() == name)
    }

    /// Whether a value is permitted.
    pub(crate) fn permits(self, value: f64) -> bool {
        match self {
            Self::Multiplicity => value > 0.0 && value.is_finite(),
            Self::HorizontalFlip | Self::VerticalFlip => value.abs() == 1.0,
            _ => value.is_finite(),
        }
    }
}

/// The values of the parameters that every instance has. They include those of
/// the instances around it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemValues([f64; 6]);

impl Default for SystemValues {
    fn default() -> Self {
        Self([1.0, 0.0, 0.0, 0.0, 1.0, 1.0])
    }
}

impl SystemValues {
    /// The value of one of them.
    #[must_use]
    pub const fn get(&self, parameter: SystemParameter) -> f64 {
        self.0[parameter as usize]
    }

    /// Combines the value of the surrounding instance with a given one.
    pub(crate) fn combine(&mut self, parameter: SystemParameter, value: f64) {
        let own = &mut self.0[parameter as usize];
        *own = match parameter {
            SystemParameter::Multiplicity
            | SystemParameter::HorizontalFlip
            | SystemParameter::VerticalFlip => *own * value,
            SystemParameter::XPosition | SystemParameter::YPosition => *own + value,
            SystemParameter::Angle => (*own + value).rem_euclid(360.0),
        };
    }

    pub(crate) fn key(&self) -> [u64; 6] {
        self.0.map(f64::to_bits)
    }
}

/// A function of the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the language")]
pub enum SystemFunction {
    /// Kelvin.
    Temperature,
    /// Volt.
    Vt,
    AbsTime,
    Simparam,
    SimparamStr,
    Simprobe,
    /// The probe, the name or function of the limiter, and its arguments.
    Limit,
    Random,
    ARandom,
    DistUniform,
    DistNormal,
    DistExponential,
    DistPoisson,
    DistChiSquare,
    DistT,
    DistErlang,
    RDistUniform,
    RDistNormal,
    RDistExponential,
    RDistPoisson,
    RDistChiSquare,
    RDistT,
    RDistErlang,
    Clog2,
    /// Drops what stands after the point.
    Rtoi,
    Itor,
    TestPlusargs,
    ValuePlusargs,
    Fopen,
    Fgets,
    Fscanf,
    Sscanf,
    Ftell,
    Fseek,
    Rewind,
    Ferror,
    Feof,
    /// The nodes of a net and the path of another node.
    AnalogNodeAlias,
    AnalogPortAlias,
    /// The inputs, then a file name or an array for each input and the
    /// output, then the control text.
    TableModel,
}

/// A task of the simulator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names are those of the language")]
pub enum SystemTask {
    Display,
    Strobe,
    Write,
    Monitor,
    Debug,
    Fdisplay,
    Fstrobe,
    Fwrite,
    Fmonitor,
    Fdebug,
    Fclose,
    Fflush,
    Swrite,
    Sformat,
    Finish,
    Stop,
    Fatal,
    Error,
    Warning,
    Info,
    BoundStep,
    Discontinuity,
}

/// What a name beginning with `$` stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SystemName {
    /// A function with its type and its arguments.
    Function(SystemFunction, Type, &'static str),
    /// A task with its arguments.
    Task(SystemTask, &'static str),
    Math(MathFunction),
    Parameter(SystemParameter),
    ParamGiven,
    PortConnected,
    /// Works in the digital part of the language only.
    Digital,
    /// Has 64 bits, which no analog variable can hold.
    Wide,
}

/// The functions and tasks. Each letter stands for one argument: `r` a real
/// number, `i` a whole number, `s` a text, `a` anything, also nothing, `e` a
/// variable or value for a random generator, `S` a variable for a text, `t`
/// any variable, `n` a net. After `?` arguments can be omitted, and `*`
/// repeats the last one.
fn table(name: &str) -> Option<SystemName> {
    use SystemFunction as F;
    use SystemName::{Function, Task};
    use SystemTask as T;
    use Type::{Integer, Real, String};
    Some(match name {
        "temperature" => Function(F::Temperature, Real, ""),
        "vt" => Function(F::Vt, Real, "?r"),
        "abstime" => Function(F::AbsTime, Real, ""),
        "simparam" => Function(F::Simparam, Real, "s?r"),
        "simparam$str" => Function(F::SimparamStr, String, "s"),
        "simprobe" => Function(F::Simprobe, Real, "ss?r"),
        "limit" => Function(F::Limit, Real, ""),
        "random" => Function(F::Random, Integer, "?e"),
        "arandom" => Function(F::ARandom, Integer, "?es"),
        "dist_uniform" => Function(F::DistUniform, Integer, "eii"),
        "dist_normal" => Function(F::DistNormal, Integer, "eii"),
        "dist_exponential" => Function(F::DistExponential, Integer, "ei"),
        "dist_poisson" => Function(F::DistPoisson, Integer, "ei"),
        "dist_chi_square" => Function(F::DistChiSquare, Integer, "ei"),
        "dist_t" => Function(F::DistT, Integer, "ei"),
        "dist_erlang" => Function(F::DistErlang, Integer, "eii"),
        "rdist_uniform" => Function(F::RDistUniform, Real, "err?s"),
        "rdist_normal" => Function(F::RDistNormal, Real, "err?s"),
        "rdist_exponential" => Function(F::RDistExponential, Real, "er?s"),
        "rdist_poisson" => Function(F::RDistPoisson, Real, "er?s"),
        "rdist_chi_square" => Function(F::RDistChiSquare, Real, "er?s"),
        "rdist_t" => Function(F::RDistT, Real, "er?s"),
        "rdist_erlang" => Function(F::RDistErlang, Real, "err?s"),
        "clog2" => Function(F::Clog2, Integer, "i"),
        "rtoi" => Function(F::Rtoi, Integer, "r"),
        "itor" => Function(F::Itor, Real, "i"),
        "test$plusargs" => Function(F::TestPlusargs, Integer, "s"),
        "value$plusargs" => Function(F::ValuePlusargs, Integer, "st"),
        "fopen" => Function(F::Fopen, Integer, "s?s"),
        "fgets" => Function(F::Fgets, Integer, "Si"),
        "fscanf" => Function(F::Fscanf, Integer, "ist*"),
        "sscanf" => Function(F::Sscanf, Integer, "sst*"),
        "ftell" => Function(F::Ftell, Integer, "i"),
        "fseek" => Function(F::Fseek, Integer, "iii"),
        "rewind" => Function(F::Rewind, Integer, "i"),
        "ferror" => Function(F::Ferror, Integer, "iS"),
        "feof" => Function(F::Feof, Integer, "i"),
        "analog_node_alias" => Function(F::AnalogNodeAlias, Integer, "ns"),
        "analog_port_alias" => Function(F::AnalogPortAlias, Integer, "ns"),
        "table_model" => Function(F::TableModel, Real, ""),
        "display" => Task(T::Display, "?a*"),
        "strobe" => Task(T::Strobe, "?a*"),
        "write" => Task(T::Write, "?a*"),
        "monitor" => Task(T::Monitor, "?a*"),
        "debug" => Task(T::Debug, "?a*"),
        "fdisplay" => Task(T::Fdisplay, "i?a*"),
        "fstrobe" => Task(T::Fstrobe, "i?a*"),
        "fwrite" => Task(T::Fwrite, "i?a*"),
        "fmonitor" => Task(T::Fmonitor, "i?a*"),
        "fdebug" => Task(T::Fdebug, "i?a*"),
        "fclose" => Task(T::Fclose, "i"),
        "fflush" => Task(T::Fflush, "?i"),
        "swrite" => Task(T::Swrite, "S?a*"),
        "sformat" => Task(T::Sformat, "Ss?a*"),
        "finish" => Task(T::Finish, "?i"),
        "stop" => Task(T::Stop, "?i"),
        "fatal" => Task(T::Fatal, "?ia*"),
        "error" => Task(T::Error, "?a*"),
        "warning" => Task(T::Warning, "?a*"),
        "info" => Task(T::Info, "?a*"),
        "bound_step" => Task(T::BoundStep, "r"),
        "discontinuity" => Task(T::Discontinuity, "?i"),
        "param_given" => SystemName::ParamGiven,
        "port_connected" => SystemName::PortConnected,
        "realtobits" | "bitstoreal" => SystemName::Wide,
        "log10" => SystemName::Math(MathFunction::Log),
        _ => return None,
    })
}

/// The names that only the digital part of the language has. A name ending in
/// `b`, `h` or `o` can also be a digital form of a display task.
const DIGITAL: &str = " monitoron monitoroff fgetc ungetc fread readmemb readmemh sdf_annotate \
    printtimescale timeformat q_initialize q_remove q_exam q_add q_full realtime time stime signed \
    unsigned dumpfile dumpvars dumpoff dumpon dumpall dumplimit \
    dumpflush dumpports driver_count driver_state driver_strength driver_delay driver_next_state \
    driver_next_strength driver_type receiver_count ";

/// The mathematical function with a name.
pub(crate) fn math(name: &str) -> Option<MathFunction> {
    use MathFunction as M;
    Some(match name {
        "ln" => M::Ln,
        "ln1p" => M::Ln1p,
        "log" => M::Log,
        "exp" => M::Exp,
        "expm1" => M::Expm1,
        "sqrt" => M::Sqrt,
        "min" => M::Min,
        "max" => M::Max,
        "abs" => M::Abs,
        "pow" => M::Pow,
        "floor" => M::Floor,
        "ceil" => M::Ceil,
        "sin" => M::Sin,
        "cos" => M::Cos,
        "tan" => M::Tan,
        "asin" => M::Asin,
        "acos" => M::Acos,
        "atan" => M::Atan,
        "atan2" => M::Atan2,
        "hypot" => M::Hypot,
        "sinh" => M::Sinh,
        "cosh" => M::Cosh,
        "tanh" => M::Tanh,
        "asinh" => M::Asinh,
        "acosh" => M::Acosh,
        "atanh" => M::Atanh,
        _ => return None,
    })
}

/// What a name beginning with `$` stands for.
pub(crate) fn system(name: &str) -> Option<SystemName> {
    let bare = name.strip_prefix('$')?;
    if let Some(parameter) = SystemParameter::find(name) {
        return Some(SystemName::Parameter(parameter));
    }
    if let Some(found) = table(bare) {
        return Some(found);
    }
    if let (Some(function), true) = (math(bare), bare != "log") {
        return Some(SystemName::Math(function));
    }
    let listed = |word: &str| {
        DIGITAL.split_whitespace().any(|digital| digital == word)
            || word.starts_with("async$")
            || word.starts_with("sync$")
    };
    let with_base = bare.strip_suffix(['b', 'h', 'o']).is_some_and(|stem| {
        matches!(
            stem,
            "display"
                | "strobe"
                | "write"
                | "monitor"
                | "fdisplay"
                | "fstrobe"
                | "fwrite"
                | "fmonitor"
                | "swrite"
        )
    });
    (listed(bare) || with_base).then_some(SystemName::Digital)
}

/// All names for which [`system`] knows something, for finding misspelt ones.
pub(crate) const NAMES: [&str; 44] = [
    "$temperature",
    "$vt",
    "$abstime",
    "$simparam",
    "$simprobe",
    "$limit",
    "$random",
    "$arandom",
    "$dist_uniform",
    "$dist_normal",
    "$rdist_uniform",
    "$rdist_normal",
    "$clog2",
    "$rtoi",
    "$itor",
    "$fopen",
    "$fclose",
    "$fgets",
    "$fscanf",
    "$sscanf",
    "$fdisplay",
    "$fstrobe",
    "$fwrite",
    "$swrite",
    "$sformat",
    "$display",
    "$strobe",
    "$write",
    "$monitor",
    "$debug",
    "$finish",
    "$stop",
    "$fatal",
    "$error",
    "$warning",
    "$info",
    "$bound_step",
    "$discontinuity",
    "$param_given",
    "$port_connected",
    "$table_model",
    "$mfactor",
    "$xposition",
    "$yposition",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_names() {
        for name in NAMES {
            assert!(!matches!(system(name), None | Some(SystemName::Digital)), "{name}");
        }
        for name in ["$displayb", "$fwriteo", "$realtime", "$sync$or$plane", "$q_add"] {
            assert_eq!(system(name), Some(SystemName::Digital), "{name}");
        }
        for name in ["$nothing", "$log", "temperature", "$infob", "$"] {
            assert_eq!(system(name), None, "{name}");
        }
    }

    #[test]
    fn combines_values_down_the_hierarchy() {
        let mut values = SystemValues::default();
        for (parameter, value) in [
            (SystemParameter::Multiplicity, 2.0),
            (SystemParameter::Multiplicity, 7.0),
            (SystemParameter::Angle, 270.0),
            (SystemParameter::Angle, 180.0),
            (SystemParameter::VerticalFlip, -1.0),
            (SystemParameter::XPosition, 1.5),
            (SystemParameter::XPosition, -1.0),
        ] {
            values.combine(parameter, value);
        }
        let get = |parameter| values.get(parameter);
        assert_eq!(get(SystemParameter::Multiplicity), 14.0);
        assert_eq!(get(SystemParameter::Angle), 90.0);
        assert_eq!(get(SystemParameter::VerticalFlip), -1.0);
        assert_eq!(get(SystemParameter::HorizontalFlip), 1.0);
        assert_eq!(get(SystemParameter::XPosition), 0.5);
    }
}
