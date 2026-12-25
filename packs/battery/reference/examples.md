<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Balancing of a module with resistors

![Parts and connections](diagrams/examples.balanced_module.svg)

```scape
import foundation.electrical.elements.reference;

component balanced_module
    % Balancing of a module with resistors
    % One of three groups starts with more charge than the others. Its resistor takes the
    % surplus of voltage away, while nothing else is connected.
    %

    components
        module = battery.packs.module(series = 3, parallel = 1, balancing = true, soc_start = [0.8, 0.75, 0.75]);
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
        zero = foundation.thermal.elements.reference;
        ground = reference;
    end

    connections
        connect(module.n, ground.V);
        connect(module.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 40 hr, `module.bleed(1).contact` is 0.

## A pack of two modules with a coolant

![Parts and connections](diagrams/examples.cooled_pack.svg)

```scape
import foundation.electrical.elements.reference;

component cooled_pack
    % A pack of two modules with a coolant
    % Two modules of eight cells give 10 A for half an hour. The state of charge falls by one half,
    % and the plates are warmer than the coolant.
    %

    components
        pack = battery.packs.pack;
        load = foundation.electrical.sources.dc_current(i0 = {10, 'A'});
        coolant = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
        zero = foundation.thermal.elements.reference;
        ground = reference;
    end

    connections
        connect(pack.p, load.p);
        connect(pack.n, load.n, ground.V);
        connect(pack.H, coolant.B);
        connect(coolant.A, zero.H);
    end
end
```

After 1800 s, `pack.part(1).cell(1).level` is 0.5000.

## A cell that ages over ten cycles

![Parts and connections](diagrams/examples.cycled_cell.svg)

```scape
import foundation.electrical.elements.reference;

component cycled_cell
    % A cell that ages over ten cycles
    % A cycler charges and discharges a cell ten times. Each cycle wears it a little,
    % and so does the time.
    %

    components
        cell = battery.cells.cell(ageing = true, soc.value = 0.1);
        cycler = battery.testing.cycler(count = 10);
        ground = reference;
    end

    connections
        connect(cell.p, cycler.p);
        connect(cell.n, cycler.n, ground.V);
    end
end
```

After 60 hr, `cycler.cycles` is 10.

## A cell after half an hour with 5 A

![Parts and connections](diagrams/examples.half_discharged.svg)

```scape
import foundation.electrical.elements.reference;

component half_discharged
    % A cell after half an hour with 5 A
    % The cell of 5 A*hr has given 2.5 A*hr. Its voltage is that without current, 3.71 V, less
    % 110 mV at the resistance, 55 mV at the fast pair and 53 mV at the slow one.
    %

    components
        cell = battery.cells.cell;
        load = foundation.electrical.sources.dc_current(i0 = {5, 'A'});
        ground = reference;
    end

    connections
        connect(cell.p, load.p);
        connect(cell.n, load.n, ground.V);
    end
end
```

After 1800 s, `cell.level` is 0.50000 and `cell.v` is 3.49 V.

## A cell with iron phosphate that warms up

![Parts and connections](diagrams/examples.warm_iron_phosphate.svg)

```scape
import foundation.electrical.elements.reference;

component warm_iron_phosphate
    % A cell with iron phosphate that warms up
    % 15 A discharge the cell for five minutes in air of 25 degC. Its surface gives heat to
    % the air through 10 K/W.
    %

    components
        cell = battery.cells.lfp_cell(thermal_port = true);
        load = foundation.electrical.sources.dc_current(i0 = {15, 'A'});
        surface = foundation.thermal.elements.resistance(resistance = {10, 'K/W'});
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
        zero = foundation.thermal.elements.reference;
        ground = reference;
    end

    connections
        connect(cell.p, load.p);
        connect(cell.n, load.n, ground.V);
        connect(cell.H, surface.A);
        connect(surface.B, air.B);
        connect(air.A, zero.H);
    end
end
```

After 300 s, `cell.level` is 0.500.

## A module with one weak cell

![Parts and connections](diagrams/examples.weak_cell.svg)

```scape
import foundation.electrical.elements.reference;

component weak_cell
    % A module with one weak cell
    % Four cells in series, of which the second has only 80 % of the capacity. It is the
    % first to be empty: when 4 A*hr are taken out, its state of charge is 0, and that
    % of the others 0.2.
    %

    components
        string = battery.packs.module(series = 4, parallel = 1, capacity_factors = [1, 0.8, 1, 1]);
        load = foundation.electrical.sources.dc_current(i0 = {5, 'A'});
        air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
        zero = foundation.thermal.elements.reference;
        ground = reference;
    end

    connections
        connect(string.p, load.p);
        connect(string.n, load.n, ground.V);
        connect(string.H, air.B);
        connect(air.A, zero.H);
    end
end
```

After 2880 s, `string.cell(1).level` is 0.2000 and `string.cell(2).level` is 0.0000.
