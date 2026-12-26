//! A diagram that is written down here. The change `add-model-editor` will make
//! diagrams from the text of a model.

use super::{Block, Diagram, End, Field, Port, Side, Symbol, Wire};

/// The motor of the first model, `docs/examples/motor.scape`.
pub fn motor() -> Diagram {
    use Field::{Electrical, Rotational};
    use Side::{Bottom, Left, Right, Top};
    let port =
        |name: &str, side, offset, field| Port { name: name.to_owned(), side, offset, field };
    let block = |name: &str, about: &str, symbol, place, size, ports| Block {
        name: name.to_owned(),
        about: about.to_owned(),
        symbol,
        place,
        size,
        ports,
    };
    let blocks = vec![
        block(
            "battery",
            "Constant voltage source",
            Symbol::Battery,
            (2, 9),
            (6, 6),
            vec![port("p", Top, 3, Electrical), port("n", Bottom, 3, Electrical)],
        ),
        block(
            "winding",
            "Resistor",
            Symbol::Resistor,
            (12, 2),
            (8, 4),
            vec![port("p", Left, 2, Electrical), port("n", Right, 2, Electrical)],
        ),
        block(
            "coil",
            "Inductor",
            Symbol::Inductor,
            (25, 2),
            (8, 4),
            vec![port("p", Left, 2, Electrical), port("n", Right, 2, Electrical)],
        ),
        block(
            "machine",
            "Rotational electromechanical converter",
            Symbol::Machine,
            (38, 7),
            (8, 8),
            vec![
                port("p", Left, 2, Electrical),
                port("n", Left, 6, Electrical),
                port("R", Right, 2, Rotational),
                port("C", Right, 6, Rotational),
            ],
        ),
        block(
            "rotor",
            "Inertia",
            Symbol::Inertia,
            (51, 6),
            (7, 6),
            vec![port("I", Left, 3, Rotational), port("J", Right, 3, Rotational)],
        ),
        block(
            "fan",
            "Rotational damper",
            Symbol::Damper,
            (63, 6),
            (8, 6),
            vec![port("R", Left, 3, Rotational), port("C", Right, 3, Rotational)],
        ),
        block(
            "ground",
            "Electrical reference",
            Symbol::Ground,
            (3, 22),
            (4, 4),
            vec![port("V", Top, 2, Electrical)],
        ),
        block(
            "frame",
            "Rotational reference",
            Symbol::Frame,
            (53, 22),
            (4, 4),
            vec![port("W", Top, 2, Rotational)],
        ),
    ];
    let wire = |from: (usize, usize), to: (usize, usize)| Wire {
        from: End { block: from.0, port: from.1 },
        to: End { block: to.0, port: to.1 },
    };
    let wires = vec![
        wire((0, 0), (1, 0)),
        wire((1, 1), (2, 0)),
        wire((2, 1), (3, 0)),
        wire((3, 1), (0, 1)),
        wire((0, 1), (6, 0)),
        wire((3, 2), (4, 0)),
        wire((4, 1), (5, 0)),
        wire((3, 3), (7, 0)),
        wire((5, 1), (7, 0)),
    ];
    Diagram { blocks, wires }
}
