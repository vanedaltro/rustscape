/* Models with solutions that can be written down. */
#ifndef MODELS_H
#define MODELS_H

/* From an empty start, the level is q*R*(1 - exp(-t/(A*R))) for an inflow q, the
 * area A = 2 m^2 and the resistance R = 100 s/m^2 of the drain. */
static const char TANK[] =
    "component tank\n"
    "  inputs\n"
    "    inflow = {0, 'm^3/s'};\n"
    "  end\n"
    "  parameters\n"
    "    area = {2, 'm^2'};\n"
    "    drain = {100, 's/m^2'};\n"
    "  end\n"
    "  variables\n"
    "    level = {value = {0, 'm'}, priority = priority.high};\n"
    "  end\n"
    "  equations\n"
    "    area*der(level) == inflow - level/drain;\n"
    "  end\n"
    "end\n";

/* A pendulum of one body. */
static const char PENDULUM[] =
    "mechanism pendulum\n"
    "  bodies\n"
    "    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});\n"
    "  end\n"
    "  joints\n"
    "    hinge = revolute(ground, bob, [0 -1 0]);\n"
    "  end\n"
    "end\n";

/* A tank that begins to leak faster, or loses its level. */
static const char LEAKY[] =
    "component leaky\n"
    "  inputs\n"
    "    inflow = {0.01, 'm^3/s'};\n"
    "  end\n"
    "  outputs\n"
    "    out = {0, 'cm'};\n"
    "  end\n"
    "  parameters\n"
    "    drain = {100, 's/m^2'};\n"
    "  end\n"
    "  variables\n"
    "    level = {value = {0, 'm'}, priority = priority.high};\n"
    "  end\n"
    "  equations\n"
    "    out == level;\n"
    "    law : {2, 'm^2'}*der(level) == inflow - level/drain;\n"
    "  end\n"
    "  faults\n"
    "    fault leak % A crack beside the drain\n"
    "      parameters\n"
    "        factor = 0.5; % What is left of the resistance\n"
    "      end\n"
    "      changes\n"
    "        drain = drain*factor;\n"
    "      end\n"
    "    end\n"
    "    fault wrong\n"
    "      equations\n"
    "        law : der(level)*{1, 's/m'} == sqrt(-1 - level/{1, 'm'}*0);\n"
    "      end\n"
    "    end\n"
    "  end\n"
    "end\n";

/* A robot with one body that has a mesh. */
static const char ROBOT[] =
    "<robot name=\"brick\"><link name=\"base\"/><link name=\"arm\"><inertial>"
    "<mass value=\"1\"/><inertia ixx=\"1\" iyy=\"1\" izz=\"1\"/></inertial><visual>"
    "<geometry><mesh filename=\"package://missing.stl\"/></geometry></visual></link>"
    "<joint name=\"hinge\" type=\"continuous\"><parent link=\"base\"/>"
    "<child link=\"arm\"/></joint></robot>\n";

/* A lamp that is switched on after 1 s. */
static const char LAMP[] =
    "component lamp\n"
    "  variables\n"
    "    light = {0, 'W'};\n"
    "  end\n"
    "  modecharts (ExternalAccess = observe)\n"
    "    state = modechart\n"
    "      modes\n"
    "        mode off\n"
    "          equations\n"
    "            light == {0, 'W'};\n"
    "          end\n"
    "        end\n"
    "        mode lit\n"
    "          equations\n"
    "            light == {60, 'W'};\n"
    "          end\n"
    "        end\n"
    "      end\n"
    "      transitions\n"
    "        off -> lit : time > {1, 's'};\n"
    "      end\n"
    "    end\n"
    "  end\n"
    "end\n";

/* A capacitor that is charged through a resistor. */
static const char CIRCUIT[] =
    "component circuit\n"
    "  components\n"
    "    source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});\n"
    "    series = foundation.electrical.elements.resistor(R = {1, 'kOhm'});\n"
    "    store = foundation.electrical.elements.capacitor(c = {1, 'uF'},\n"
    "        vc = {value = {0, 'V'}, priority = priority.high});\n"
    "    ground = foundation.electrical.elements.reference;\n"
    "  end\n"
    "  connections\n"
    "    connect(source.p, series.p);\n"
    "    connect(series.n, store.p);\n"
    "    connect(source.n, store.n, ground.V);\n"
    "  end\n"
    "end\n";

/* The output is the rate of change of the input. */
static const char SLOPE[] =
    "component slope\n"
    "  inputs\n"
    "    u = {0, 'V'};\n"
    "  end\n"
    "  outputs\n"
    "    y = {0, 'V/s'};\n"
    "  end\n"
    "  equations\n"
    "    y == der(u);\n"
    "  end\n"
    "end\n";

/* The mistake is in line 9, where an equation begins in column 5. */
static const char WRONG[] =
    "component wrong\n"
    "  parameters\n"
    "    R = {1, 'kOhm'};\n"
    "  end\n"
    "  variables\n"
    "    v = {0, 'V'};\n"
    "  end\n"
    "  equations\n"
    "    v == R;\n"
    "  end\n"
    "end\n";

/* At rest, 100 V at 50 Hz drive 100 V/|2 + j pi| Ohm = 26.8515 A through the coil,
 * which are atan(pi/2) = 1.00388 rad behind. */
static const char COIL[] =
    "component coil\n"
    "  parameters\n"
    "    L = {10, 'mH'};\n"
    "  end\n"
    "  variables\n"
    "    i = {value = {0, 'A'}, priority = priority.high};\n"
    "    theta = {value = {0, 'rad'}, priority = priority.high};\n"
    "    P = {0, 'W'};\n"
    "  end\n"
    "  equations\n"
    "    der(theta) == {100*pi, 'rad/s'};\n"
    "    {100, 'V'}*sin(theta) == L*der(i) + {2, 'Ohm'}*i;\n"
    "    P == {2, 'Ohm'}*i^2;\n"
    "  end\n"
    "end\n";

#endif
