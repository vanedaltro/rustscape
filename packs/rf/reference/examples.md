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
