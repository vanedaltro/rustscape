# Tutorial: gears and a controller for a robot arm

A robot arm lags behind the angle that it should have. This page finds gears and a controller for its shoulder that keep the error small and the motor cool. It takes about 20 minutes, and you should know the first part of the [tutorial](README.md).

Work in a copy of this directory. The arm itself is an [example](../examples/robot), whose masses and joints come from a CAD file, so copy three of its files too. If your copy is not beside `docs/examples`, change the paths:

```sh
cp ../examples/robot/robot_arm.scape ../examples/robot/robot_arm.step ../examples/robot/joint_drive.scape arm
```

Lines with `$` are what you type. Numbers are rounded, and `...` stands for lines left out.

## 1. The question

The shoulder turns by 60 degrees in 0.8 s, sometimes with 1 kg in the gripper and sometimes with nothing. Choose the ratio of its gears and the gain of its controller.

| | |
|---|---|
| Wanted | As little heat in the motor as possible, for the move with the load |
| Error | At most 0.5 degrees behind or ahead at any moment, with and without the load. This includes how far the arm swings past its end |
| Motor | At most 4 A, 6000 rpm and 24 V |
| Controller | A gain of at most 1000 V/rad. Above this, a real one would answer to the noise of its sensor |

Why is this not obvious? Gears with a high ratio let the motor turn fast with little torque, so with little current and heat. But a fast motor gives a voltage against its supply, which the controller has to overcome, and that takes a larger error. And the joint feels the inertia of the rotor times the square of the ratio.

## 2. The model

`arm/loaded_arm.scape` is the arm of the example with a load. A mechanism can extend another one with `<`:

```scape
mechanism loaded_arm < robot_arm
    % The robot arm with something in its gripper
    parameters
        load = {1, 'kg'};
    end
    bodies
        held = sphere(load, {20, 'mm'});
    end
    joints
        grip = fixed(gripper, held, on_parent = {[60 0 12.5], 'mm'});
    end
end
```

`arm/smooth_move.scape` is the wanted angle. Its speed and acceleration are zero at both ends:

```scape
component smooth_move
    % An angle that begins and ends its way without a jerk
    parameters
        travel = {60, 'deg'};
        duration = {0.8, 's'};
    end
    outputs
        y = {0, 'rad'};  % y:right
    end
    intermediates
        part = min(time / duration, 1);  % Of the time
    end
    equations
        y == travel * (part - sin(2 * pi * part) / (2 * pi));
    end
end
```

`arm/shoulder_drive.scape` has the same motor and controller as the drive `joint_drive` of the example, but as equations. So the error, the current and the heat have names. The last equation has the inertia of the rotor, once multiplied by the ratio there and once in `speed`:

```scape
component shoulder_drive
    % Motor, gears and controller of the shoulder
    parameters
        ratio = 100;               % Turns of the motor for one of the joint
        Kp = {150, 'V/rad'};       % Gain of the controller
        Td = {50, 'ms'};           % Time by which it looks ahead
        Ti = {0.3, 's'};           % Time in which it corrects what stays
        Tf = {5, 'ms'};            % Time over which it smooths the rate of change
        K = {0.03, 'V*s/rad'};     % Constant of the motor
        R = {1, 'Ohm'};            % Resistance of its winding
        rotor = {1e-5, 'kg*m^2'};  % Inertia of its rotor
    end
    inputs
        wanted = {0, 'rad'};  % wanted:left
    end
    nodes
        J = foundation.mechanical.rotational.rotational;  % J:right
    end
    variables
        angle = {value = {0, 'deg'}, priority = priority.high};
        past = {value = {0, 'rad'}, priority = priority.high};   % Smoothed deviation
        sum = {value = {0, 'rad*s'}, priority = priority.high};  % Integral of the deviation
        deviation = {0, 'deg'};                                  % Above zero while the joint is behind
        voltage = {0, 'V'};
        current = {0, 'A'};
        speed = {0, 'rpm'};   % Of the motor
        torque = {0, 'N*m'};  % On the joint
        heat = {0, 'W'};      % In the winding
    end
    branches
        torque : * -> J.t;
    end
    equations
        % The controller
        deviation == wanted - angle;
        Tf * der(past) == deviation - past;
        der(sum) == deviation;
        voltage == Kp * (deviation + Td * (deviation - past) / Tf + sum / Ti);
        % The motor, whose speed gives a voltage against the current
        voltage == R * current + K * speed;
        heat == R * current^2;
        % The gears, which divide the speed and multiply the torque
        der(angle) == J.w;
        speed == ratio * J.w;
        torque == ratio * (K * current - rotor * der(speed));
    end
end
```

The drive of the example cuts the voltage off at 24 V. This one does not, because 24 V is one of our limits: a design that needs more is no answer.

`arm/one_arm.scape` puts them together. The other two joints hold their places with drives of the example:

```scape
component one_arm
    % An arm that turns in its shoulder and holds its other joints
    parameters
        load = {1, 'kg'};
        ratio = 100;
        Kp = {150, 'V/rad'};
    end
    inputs
        wanted = {0, 'rad'};  % wanted:left
    end
    components
        robot = loaded_arm(load = load);
        shoulder = shoulder_drive(ratio = ratio, Kp = Kp);
        elbow = joint_drive;
        wrist = joint_drive;
        rest = foundation.signal.sources.constant(c = {0, 'rad'});
    end
    connections
        connect(wanted, shoulder.wanted);
        connect(rest.y, elbow.wanted, wrist.wanted);
        connect(shoulder.J, robot.shoulder_motor);
        connect(elbow.J, robot.elbow_motor);
        connect(wrist.J, robot.wrist_motor);
    end
end
```

The design has to work with the load and without it. A search can compute several cases, but only for parameters that a finished model can change, and the masses of a mechanism are not among them. So `arm/shoulder_test.scape` lets two arms with the same drive make the move side by side:

```scape
component shoulder_test
    % Two equal arms make the same move, one of them with a load
    parameters
        ratio = 100;          % Of the gears at both shoulders
        Kp = {150, 'V/rad'};  % Gain of both controllers
    end
    components
        move = smooth_move;
        empty = one_arm(load = {1, 'g'}, ratio = ratio, Kp = Kp);
        loaded = one_arm(load = {1, 'kg'}, ratio = ratio, Kp = Kp);
    end
    connections
        connect(move.y, empty.wanted, loaded.wanted);
    end
end
```

This is how the drive of the example does, with a ratio of 100 and a gain of 150 V/rad:

```console
$ rustscape check arm --model shoulder_test
7 files, 0 errors, 0 warnings or notes
$ rustscape run arm shoulder_test --stop "1.2 s" --interval "0.2 s" --record "*.shoulder.deviation"
time [s],empty.shoulder.deviation [deg],loaded.shoulder.deviation [deg]
0.0,0.0,0.0
0.2,1.3120,1.7997
0.4,1.9304,2.0705
0.6,-0.2384,-0.5651
0.8,-1.7214,-1.9273
1.0,-0.9434,-0.9318
1.2,-0.3771,-0.3560
```

The arm is 2 degrees behind on the way and almost 2 degrees too far when it should stand still. That is four times too much.

## 3. The search

The limits are in `arm/search.json`. A positive deviation means that the arm is behind, a negative one that it is ahead. The motor works hardest while it lifts the load, so only the arm with the load has limits for its motor, and none for braking:

```json
{
  "vary": ["Kp = 50 .. 1000 V/rad"],
  "goals": ["smallest integral(loaded.shoulder.heat)"],
  "limits": [
    "max(empty.shoulder.deviation) <= 0.5 deg",
    "min(empty.shoulder.deviation) >= -0.5 deg",
    "max(loaded.shoulder.deviation) <= 0.5 deg",
    "min(loaded.shoulder.deviation) >= -0.5 deg",
    "max(loaded.shoulder.current) <= 4 A",
    "max(loaded.shoulder.speed) <= 6000 rpm",
    "max(loaded.shoulder.voltage) <= 24 V"
  ]
}
```

The range of the ratio is not in the file, since we will change it. Options add to what the file says:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --problem arm/search.json --vary "ratio = 50 .. 300"
The best design that keeps all limits:
  Kp = 1000 V/rad, the highest value allowed
  ratio = 168.08

Goal:
  smallest integral(loaded.shoulder.heat): 1.9934 W*s

Limits:
  max(empty.shoulder.deviation) <= 0.5 deg: 0.4826 deg
  min(empty.shoulder.deviation) >= -0.5 deg: -0.3792 deg
  max(loaded.shoulder.deviation) <= 0.5 deg: 0.5 deg, decides
  min(loaded.shoulder.deviation) >= -0.5 deg: -0.3936 deg
  max(loaded.shoulder.current) <= 4 A: 2.5767 A
  max(loaded.shoulder.speed) <= 6000 rpm: 4234.97 rpm
  max(loaded.shoulder.voltage) <= 24 V: 14.383 V

If something changes:
  Kp by 1 V/rad more: goal -3.15e-5 W*s
  ratio by 1 more: goal -0.01328 W*s
  max(loaded.shoulder.deviation) <= 0.5 deg, with 1 deg more: goal -5.052 W*s

How it was found:
  searched, so a better design can exist
  8 of 8 searches ended at a design as good as this
...
```

## 4. What the answer says

- **What decides:** the error on the way with the load. The arm swings past its end by less, the arm without the load is a little better, and the motor could do more: it needs 2.6 of 4 A, 4235 of 6000 rpm and 14 of 24 V. A motor that only bears more of them would not help.
- **The gain** is at the end of its range. More of it would hardly save heat by itself, but it would make the error smaller, and so leave room for a higher ratio.
- **The ratio** matters: one more saves 0.013 J, or 0.7 % of the heat. (1 W*s is 1 J.) But it would break the limit.
- **The price of the error:** 5 J for a degree. This holds only for small changes: 0.01 degrees less cost 0.05 J more. The price rises on the way, as a stricter limit shows below.
- **How sure it is:** all eight searches began elsewhere and ended here.

With 0.1 degrees less, the price alone would promise 0.5 J more. A search says what it really costs:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --problem arm/search.json --vary "ratio = 50 .. 300" --limit "max(loaded.shoulder.deviation) <= 0.4 deg" --starts 2
The best design that keeps all limits:
  Kp = 1000 V/rad, the highest value allowed
  ratio = 128.47

Goal:
  smallest integral(loaded.shoulder.heat): 2.8288 W*s
...
  max(loaded.shoulder.deviation) <= 0.4 deg, with 1 deg more: goal -13.56 W*s
...
```

It is 0.8 J, and the next small step would cost almost three times as much as the first.

Is a higher ratio always cooler? Without any limits, with the same gain and a wider range:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --goal "smallest integral(loaded.shoulder.heat)" --vary "ratio = 50 .. 600" --set "Kp=1000 V/rad" --starts 2
The best design:
  ratio = 292.7

Goal:
  smallest integral(loaded.shoulder.heat): 1.4311 W*s
...
```

No: above 293, the motor mostly accelerates its own rotor. The error keeps us far below that.

## 5. Gears that one can buy

Gears come with certain ratios. A list takes the place of the range. Two starts for each ratio are enough, as the first search has shown:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --problem arm/search.json --vary "ratio = 50, 80, 100, 120, 160, 200" --starts 2
The best design that keeps all limits:
  Kp = 1000 V/rad, the highest value allowed
  ratio = 160

Goal:
  smallest integral(loaded.shoulder.heat): 2.1103 W*s
...
  max(loaded.shoulder.deviation) <= 0.5 deg: 0.4789 deg, decides
...
If something changes:
  Kp by 1 V/rad more: goal -3.30e-5 W*s
  ratio = 120: goal 3.1323 W*s
  ratio = 200: goal 1.6822 W*s, misses a limit
...
```

160 costs 6 % more heat than the best ratio of all, and 120 would cost half as much again. 200 would be cooler, but too far behind.

## 6. A check

The numbers of an answer come from ordinary runs, so a run with this design must show them:

```console
$ rustscape run arm shoulder_test --stop "1.2 s" --interval "0.2 s" --set "ratio=160" --set "Kp=1000 V/rad" --record "loaded.shoulder.deviation" --record "loaded.shoulder.current" --record "loaded.shoulder.speed"
time [s],loaded.shoulder.deviation [deg],loaded.shoulder.current [A],loaded.shoulder.speed [rpm]
0.0,0.0,0.0,0.0
0.2,0.3131,2.6462,1950.55
0.4,0.4480,0.9775,4030.11
0.6,-0.0629,-0.9785,2081.50
0.8,-0.3717,0.0258,-14.50
1.0,-0.1972,0.0832,-21.08
1.2,-0.0846,0.0840,-9.83
```

The largest error is between 0.2 and 0.4 s, so the table does not have it. The search looks between the rows and the steps too.

With `--view arm.html`, the command writes a page with the motion instead of the table. Both arms stand in the same place there, so they look like one.

## 7. What a smaller error costs

Is 0.5 degrees the right limit? A second goal answers with a curve of designs, of which none is better than another in both:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --problem arm/search.json --vary "ratio = 50 .. 300" --goal "smallest max(loaded.shoulder.deviation)" --points 5 --starts 2
5 designs, of which none is better than another in both goals:

  Kp [V/rad]    ratio  smallest integral(loaded.shoulder.heat) [W*s]  smallest max(loaded.shoulder.deviation) [deg]  limits that decide
        1000   168.08                                         1.9934                                            0.5  max(loaded.shoulder.deviation) <= 0.5 deg
        1000   151.18                                         2.2632                                         0.4562  -
        1000   133.60                                         2.6735                                         0.4123  -
        1000   114.66                                         3.3609                                         0.3685  -
        1000    91.53                                         4.8748                                         0.3246  max(loaded.shoulder.current) <= 4 A
...
```

Each step towards a smaller error costs more than the one before: the first 0.04 degrees cost 0.3 J, the last ones 1.5 J. At 0.32 degrees, the current reaches its limit, and this motor can do no better. A stricter limit has no design at all, and the command says what stands in the way:

```console
$ rustscape optimise arm shoulder_test --stop "1.2 s" --problem arm/search.json --vary "ratio = 50 .. 300" --limit "max(loaded.shoulder.deviation) <= 0.25 deg" --starts 2
No design was found that keeps all limits. The closest one:
...
These limits cannot be kept together with the given choices:
  max(loaded.shoulder.current) <= 4 A
  max(loaded.shoulder.deviation) <= 0.25 deg
...
```

With `--format csv` or `--output curve.csv`, the curve is a table for a spreadsheet, with the measure of every limit.

## What next

- [The best design](../command-line.md#the-best-design) lists all measures, limits and options, and how to choose among whole parts, such as motors with their constants.
- [All languages](../bindings.md#the-best-design) have the same search, and [a notebook](../bindings/python.md#the-best-design) shows its progress.
- What the model leaves out matters for a real arm: friction and play in the gears, how hot the winding gets, and the steps in which a digital controller computes.
