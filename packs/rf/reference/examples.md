<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# Examples

## Attenuator between two ports

![Parts and connections](diagrams/examples.attenuator_between_ports.svg)

```scape
component attenuator_between_ports
    % Attenuator between two ports
    % A source of 50 Ohm sends a wave through an attenuator of 10 dB. With a source of 2 V, a matched load without the attenuator would
    % get 1 V, and with it 0.316 V. Over frequency, S21 is -10 dB, and the noise figure is 10 dB.
    %

    components
        input = rf.port(port_number = 1);                          % at(1, 1)
        pad = rf.attenuator(loss = 10);                            % at(1, 2)
        output = rf.port(port_number = 2);                         % at(1, 3)
        level = foundation.signal.sources.constant(c = {2, 'V'});  % at(2, 1)
    end

    connections
        connect(level.y, input.e);
        connect(input.p, pad.p1);
        connect(pad.p2, output.p);
        connect(input.n, pad.n1, pad.n2, output.n, *);
    end
end
```

After 1 ms, `output.v` is 316.2 mV.

## Crosstalk between two coupled lines

![Parts and connections](diagrams/examples.crosstalk_of_two_lines.svg)

```scape
component crosstalk_of_two_lines
    % Crosstalk between two coupled lines
    % A step of 1 V travels along one of two conductors, which end in 50 Ohm on all sides. The near end of the other one has 0.2 V for
    % twice the delay. Both modes have the same speed, so its far end gets nothing. In boards with air above they do not have, and a
    % short pulse arrives there too: change travel_odd to see it.
    %

    components
        step = foundation.signal.sources.step(before = {0, 'V'}, after = {2, 'V'}, t_step = {1, 'ns'});                               % at(1, 1)
        source = rf.port(port_number = 1);                                                                                            % at(2, 1)
        arrives = rf.port(port_number = 2);                                                                                           % at(4, 1)
        near = rf.port(port_number = 3);                                                                                              % at(2, 2)
        far = rf.port(port_number = 4);                                                                                               % at(4, 2)
        lines = rf.coupled_lines(Z_even = {75, 'Ohm'}, Z_odd = {33.333333, 'Ohm'}, travel_even = {3, 'ns'}, travel_odd = {3, 'ns'});  % at(3, 1)
    end

    connections
        connect(step.y, source.e);
        connect(source.p, lines.p1);
        connect(lines.p2, arrives.p);
        connect(near.p, lines.p3);
        connect(lines.p4, far.p);
        connect(source.n, arrives.n, near.n, far.n, lines.n, *);
    end
end
```

After 5 ns, `near.v` is 0.2 V.

## Echoes on a line that does not match

![Parts and connections](diagrams/examples.echoes_on_a_line.svg)

```scape
component echoes_on_a_line
    % Echoes on a line that does not match
    % A step of 1 V behind 50 Ohm enters a line of 100 Ohm. A wave of 2/3 V travels to the load of 300 Ohm, where another 1/3 V turns
    % back, so the load gets 1 V 2 ns after the step. The wave of 1/3 V is at the source after 4 ns, and so on, until 0.857 V are left,
    % as with two plain wires.
    %

    components
        step = foundation.signal.sources.step(before = {0, 'V'}, after = {1, 'V'}, t_step = {1, 'ns'});  % at(1, 1)
        source = rf.port(port_number = 1);                                                               % at(2, 1)
        line = rf.line(Z = {100, 'Ohm'}, travel = {2, 'ns'});                                            % at(3, 1)
        load = foundation.electrical.elements.resistor(R = {300, 'Ohm'});                                % at(4, 1)
    end

    connections
        connect(step.y, source.e);
        connect(source.p, line.p1);
        connect(line.p2, load.p);
        connect(source.n, line.n1, line.n2, load.n, *);
    end
end
```

After 4 ns, `load.v` is 1 V.

## Matching network from 50 Ohm to 200 Ohm

![Parts and connections](diagrams/examples.matching_network.svg)

```scape
component matching_network
    % Matching network from 50 Ohm to 200 Ohm
    % A coil in series and a capacitor across the larger resistance match both at 100 MHz. There, all power arrives, and nothing comes
    % back: with a source of 1 V, the load of 200 Ohm gets a wave of 1 V too, while 50 Ohm would get 0.5 V. It comes a sixth of a turn
    % later than the source, so at the end of a period the voltage is -0.866 V.
    %

    components
        input = rf.port(port_number = 1);                                                 % at(1, 1)
        coil = foundation.electrical.elements.inductor(l = {137.83222, 'nH'});            % at(1, 2)
        capacitor = foundation.electrical.elements.capacitor(c = {13.783222, 'pF'});      % at(2, 3)
        output = rf.port(port_number = 2, R = {200, 'Ohm'});                              % at(1, 4)
        wave = foundation.signal.sources.sine(amp = {1, 'V'}, frequency = {100, 'MHz'});  % at(2, 1)
    end

    connections
        connect(wave.y, input.e);
        connect(input.p, coil.p);
        connect(coil.n, capacitor.p, output.p);
        connect(input.n, capacitor.n, output.n, *);
    end
end
```

After 200 ns, `output.v` is -0.866 V.

## A diode as a mixer

![Parts and connections](diagrams/examples.mixer_with_a_diode.svg)

```scape
component mixer_with_a_diode
    % A diode as a mixer
    % A signal of 2.4 GHz and an oscillator of 2.3 GHz meet at a diode. Its curve bends, so their difference of 100 MHz appears too,
    % and a capacitor and a coil keep most of the rest away from the output. A run over time shows all of it together. The spectrum
    % of the state that repeats, with the tones 2.4 GHz and 2.3 GHz, tells the frequencies apart.
    %

    components
        signal = foundation.signal.sources.sine(amp = {50, 'mV'}, frequency = {2.4, 'GHz'});           % at(3, 1)
        oscillator = foundation.signal.sources.sine(amp = {1, 'V'}, frequency = {2.3, 'GHz'});         % at(3, 2)
        both = foundation.signal.arithmetic.add;                                                       % at(2, 1)
        input = rf.port(port_number = 1);                                                              % at(1, 1)
        back = foundation.electrical.elements.inductor(l = {20, 'nH'});                                % at(2, 2)
        diode = foundation.electrical.elements.exponential_diode(I_s = {50, 'nA'}, R_s = {6, 'Ohm'});  % at(1, 2)
        short = foundation.electrical.elements.capacitor(c = {5, 'pF'});                               % at(2, 3)
        stop = foundation.electrical.elements.inductor(l = {40, 'nH'});                                % at(1, 3)
        output = rf.port(port_number = 2);                                                             % at(1, 4)
    end

    connections
        connect(signal.y, both.u1);
        connect(oscillator.y, both.u2);
        connect(both.y, input.e);
        connect(input.p, back.p, diode.p);
        connect(diode.n, short.p, stop.p);
        connect(stop.n, output.p);
        connect(input.n, back.n, short.n, output.n, *);
    end
end
```

After 40 ns, `output.v` is 0.1705 V.

## A strip that matches 100 Ohm to 50 Ohm

![Parts and connections](diagrams/examples.quarter_wave_strip.svg)

```scape
component quarter_wave_strip
    % A strip that matches 100 Ohm to 50 Ohm
    % A quarter of a wave turns impedances around: a line of 70.7 Ohm makes 50 Ohm of 100 Ohm. On this board, that is a strip of
    % 0.618 mm, and a quarter at 5 GHz is 9.162 mm. All power arrives, so the voltage is 1.414 times that of a matched load at the
    % source, a quarter of a period later.
    %

    components
        wave = foundation.signal.sources.sine(amp = {2, 'V'}, frequency = {5, 'GHz'});                                                                                            % at(1, 1)
        input = rf.port(port_number = 1);                                                                                                                                         % at(2, 1)
        strip = rf.microstrip(width = {0.6180667, 'mm'}, height = {0.508, 'mm'}, permittivity = 3.55, length = {9.162161, 'mm'}, frequency = {5, 'GHz'}, thickness = {0, 'mm'});  % at(3, 1)
        output = rf.port(port_number = 2, R = {100, 'Ohm'});                                                                                                                      % at(4, 1)
    end

    connections
        connect(wave.y, input.e);
        connect(input.p, strip.p1);
        connect(strip.p2, output.p);
        connect(input.n, strip.n1, strip.n2, output.n, *);
    end
end
```

After 2 ns, `output.v` is -1.414 V.
