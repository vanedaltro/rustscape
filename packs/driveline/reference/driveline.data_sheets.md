<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.data\_sheets

## `centrifugal_clutch`

Mass of the shoes of a centrifugal clutch from its data sheet
Finds mass for driveline.clutches.centrifugal\_clutch, so that the slipping clutch passes on the torque t\_rated at
the speed w\_rated, if it begins to grip at w\_engage.

**Equations:** mass = t\_rated/(shoes \* friction \* centre \* drum \* (w\_rated^2 - w\_engage^2)).
The numbers contradict each other if w\_rated is not above w\_engage.

```scape
mass = centrifugal_clutch(t_rated, w_rated, w_engage, shoes, centre, drum, friction)
```

## `flexible_coupling`

Damping of a flexible coupling from its data sheet
Finds damping for driveline.couplings.flexible\_coupling. relative\_damping is the energy lost in one swing over the largest energy of
the spring, resonance\_factor the growth of a swing in resonance, and w the angular frequency at
which the coupling swings. DIN 740 defines both numbers.

**Equations:** damping = relative\_damping \* stiffness/(2 pi w), because a damper takes pi \* damping \* w \* twist^2 in each swing.
The numbers contradict each other if resonance\_factor differs from 2 pi/relative\_damping by more than 15 %.

```scape
damping = flexible_coupling(stiffness, relative_damping, resonance_factor, w)
```

## `harmonic_drive`

Spring of a harmonic drive from two points of its data sheet
Finds stiffness and stiffening for driveline.gears.harmonic\_drive, or for driveline.couplings.flexible\_coupling. The drive
twists by twist\_1 under the torque t\_1, and by twist\_2 under the larger torque t\_2. Data sheets that list
stiffnesses K\_1 up to t\_1 and K\_2 beyond it mean twist\_1 = t\_1/K\_1 and twist\_2 = twist\_1 + (t\_2 - t\_1)/K\_2.

**Equations:** stiffening = (t\_2/twist\_2 - t\_1/twist\_1)/(twist\_2^2 - twist\_1^2) and
stiffness = t\_1/twist\_1 - stiffening \* twist\_1^2.
The numbers contradict each other if the drive becomes softer under load, or if it would have
no stiffness left without load.

```scape
[stiffness, stiffening] = harmonic_drive(t_1, twist_1, t_2, twist_2)
```

## `propeller`

Curves of a propeller from a test at rest
Finds C\_T and C\_P for driveline.loads.propeller from the thrust and the power at the shaft that a propeller has at the
speed w while it does not move. C\_T\_shape and C\_P\_shape are the curves of a similar
propeller that begin at the advance ratio 0; they are stretched to go through the test.

**Equations:** C\_T = thrust/(density n^2 diameter^4) and C\_P = power/(density n^3 diameter^5) at rest, with
n = w/(2 pi).
The numbers contradict each other if the power is less than thrust^1.5/sqrt(density/2 pi diameter^2), which
even an ideal propeller needs to push the air away, by the theory of W. J. M. Rankine and R. E. Froude.

```scape
[C_T, C_P] = propeller(thrust, power, w, diameter, density, C_T_shape, C_P_shape)
```

## `screw`

Friction of a screw from the efficiencies of its data sheet
Finds friction for driveline.gears.lead\_screw and driveline.gears.ball\_screw. efficiency is that with which the screw pushes the nut, and
back\_efficiency that with which the nut turns the screw; 0 says that the screw locks itself.

**Equations:** with tan(a) = lead/(pi diameter), friction = cos(flank\_angle) \* tan(q) and q = atan(tan(a)/efficiency) - a. The
other efficiency is then tan(a - q)/tan(a), or 0 if this is negative.
The static\_friction of the screw must be at least as large, so set it too.
The numbers contradict each other if back\_efficiency differs from that by more than 0.05.

```scape
friction = screw(lead, diameter, flank_angle, efficiency, back_efficiency)
```

## `torque_converter`

Curves of a torque converter from its data sheet
Finds speed\_ratios, capacity and torque\_ratio for driveline.couplings.torque\_converter. ratios are the speeds of the turbine relative to the pump,
beginning with 0 and ending below 1. K is the K factor at each of them, the speed of the pump over the root of its torque, such as
{\[230, 240\], 'rpm'}/sqrt({1, 'N\*m'}), and torque\_ratios is the torque of the turbine relative to that of the pump.

**Equations:** capacity = 1/K^2. The point of equal speeds, where no torque passes, is added.
The numbers contradict each other if more power leaves than enters.

```scape
[speed_ratios, capacity, torque_ratio] = torque_converter(ratios, K, torque_ratios)
```

## `worm_gear`

Friction of a worm gear from the efficiencies of its data sheet
Finds friction and static\_friction for driveline.gears.worm\_gear. efficiency is that of the
teeth while the gear runs, and starting\_efficiency that at the moment at which it starts, both with the worm as the driver.

**Equations:** friction = cos(pressure\_angle) \* tan(q) with q = atan(tan(lead\_angle)/efficiency) - lead\_angle, and the same for
static\_friction. The gear locks itself at rest if its starting efficiency is below about one half.
The numbers contradict each other if the gear starts more easily than it runs.

```scape
[friction, static_friction] = worm_gear(lead_angle, pressure_angle, efficiency, starting_efficiency)
```
