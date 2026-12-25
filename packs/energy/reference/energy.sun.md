<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.sun

## `clear_sky`

Light of the sky
Estimates the light on the ground from the position of the sun, the height of the place, the haze and the clouds.

**Assumptions:** a cloudless sky follows the model of P. Ineichen and R. Perez, Solar Energy 73, 151 (2002), with the mass of
air of F. Kasten and A. T. Young, Applied Optics 28, 4735 (1989), and the pressure of a standard atmosphere. Clouds take
light away as F. Kasten and G. Czeplak found, Solar Energy 24, 177 (1980), and hide the sun for a share clouds of the time.

**Equations:** with the height h, a = exp(-h/8000 m), b = exp(-h/1250 m), the turbidity T\_L, the mass of air m and
s = sin(elevation), a clear sky gives total = (5.09e-5 h + 0.868) strength s exp(-(3.92e-5 h + 0.0387) m (a + b (T\_L - 1)))
and direct = (0.664 + 0.163/a) strength exp(-0.09 m (T\_L - 1)), but no more than
total (1 - (0.1 - 0.2 exp(-T\_L))/(0.1 + 0.882/a))/s. Clouds multiply total by 1 - 0.75 clouds^3.4 and
direct by 1 - clouds. diffuse = total - s direct.
Energy: exchanges none; it is a signal.
Limits: the light is 0 while the sun is below the horizon, without dawn. Measured light is better where it exists; connect
it to energy.sun.tilted\_plane instead.

| Input | Unit | Meaning |
| --- | --- | --- |
| `direction` | `1 by 3 array` | S |
| `strength` | `W/m^2` | E0 |
| `clouds` |  | Share of the sky that clouds cover, from 0 to 1, c |

| Output | Unit | Meaning |
| --- | --- | --- |
| `direct` | `W/m^2` | Direct light on a plane across the rays, Eb |
| `diffuse` | `W/m^2` | Light from the sky on a level plane, Ed |
| `total` | `W/m^2` | All light on a level plane, Eg |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `altitude` | `500` | `m` | Height above the sea |
| `turbidity` | `3` |  | Turbidity of Linke: 2 for very clear air, 3 for clean air, 5 and more for haze over cities |

Equations:

```scape
intermediates(Access = private)
    s = min(max(direction(3), 0), 1);
    air = pressure / (s + 0.50572 * (6.07995 + 180 / pi * asin(s))^(-1.6364));
    all_clear = (5.09e-5 * h + 0.868) * strength * s * exp(-(3.92e-5 * h + 0.0387) * air * (a + b * (turbidity - 1)));
    beam_clear = (0.664 + 0.163 / a) * strength * exp(-0.09 * air * (turbidity - 1));
    beam_most = all_clear * (1 - (0.1 - 0.2 * exp(-turbidity)) / (0.1 + 0.882 / a)) / max(s, 1e-6);
    cover = min(max(clouds, 0), 1);
end

equations
    assert(altitude >= {-500, 'm'} && altitude <= {9000, 'm'}, 'altitude must be between -500 m and 9000 m');
    assert(turbidity >= 1 && turbidity <= 20, 'turbidity must be between 1 and 20');
    total == all_clear * (1 - 0.75 * cover^3.4);
    direct == min(beam_clear, beam_most) * (1 - cover);
    diffuse == total - s * direct;
end
```

## `days_since_2000`

Days since noon of 1 January 2000
The time is universal time. The formula holds from March 1900 to February 2100.

**Equations:** d = 367 Y - floor(7 (Y + floor((M + 9)/12))/4) + floor(275 M/9) + D - 730531.5 + hour/24.

```scape
d = days_since_2000(year, month, day, hour)
```

## `position`

Position of the sun
Tells where the sun stands in the sky for a place and a moment. The run starts at the given date and hour.

**Assumptions:** the approximate formulas of the Astronomical Almanac, which J. J. Michalsky describes in Solar Energy 40,
227 (1988). They are right within 0.01 degrees from 1950 to 2050. The bending of the rays by the air, which lifts
the sun by half a degree at the horizon and by less than 0.1 degrees above 10 degrees, is left out.

**Equations:** with n days since noon of 1 January 2000, the mean longitude L = 280.460 + 0.9856474 n and the mean anomaly
g = 357.528 + 0.9856003 n, all in degrees, the longitude of the sun is l = L + 1.915 sin(g) + 0.020 sin(2 g), and the
tilt of the axis of the earth e = 23.439 - 0.0000004 n. This gives the direction \[cos(l), cos(e) sin(l), sin(e) sin(l)\],
which is turned by the sidereal time 6.697375 + 0.0657098242 n + UT in hours, by the longitude and by the latitude.
The distance is 1.00014 - 0.01671 cos(g) - 0.00014 cos(2 g) times its mean, and strength falls with its square.
Energy: exchanges none; it is a signal.
direction has the parts towards east, north and up. azimuth counts from north over east, and jumps from 360 to 0 degrees
where the sun passes north.

| Output | Unit | Meaning |
| --- | --- | --- |
| `direction` | `1 by 3 array` | Direction to the sun, S |
| `elevation` | `deg` | Angle above the horizon, el |
| `azimuth` | `deg` | Angle from north over east, az |
| `strength` | `W/m^2` | Light outside the atmosphere on a plane across the rays, E0 |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `year` | `2026` |  | Year |
| `month` | `6` |  | Month from 1 to 12 |
| `day` | `21` |  | Day of the month |
| `hour` | `0` |  | Hour in universal time at which the run starts, from 0 to 24 |
| `latitude` | `48` | `deg` | Latitude, positive in the north |
| `longitude` | `10` | `deg` | Longitude, positive in the east |
| `solar_constant` | `1361` | `W/m^2` | Light outside the atmosphere at the mean distance |

Equations:

```scape
intermediates(Access = private)
    n = start + time / {86400, 's'};
    degree = pi / 180;
    g = degree * (357.528 + 0.9856003 * n);
    l = degree * (280.460 + 0.9856474 * n + 1.915 * sin(g) + 0.020 * sin(2 * g));
    e = degree * (23.439 - 0.0000004 * n);
    turned = pi / 12 * (6.697375 + 0.0657098242 * n + hour + time / {3600, 's'}) + longitude;
    across = cos(l) * cos(turned) + cos(e) * sin(l) * sin(turned);  % Towards the meridian in the plane of the equator
    west = cos(l) * sin(turned) - cos(e) * sin(l) * cos(turned);
    north = sin(e) * sin(l);  % Along the axis of the earth
    distance = 1.00014 - 0.01671 * cos(g) - 0.00014 * cos(2 * g);
end

equations
    assert(abs(latitude) <= pi / 2, 'latitude must be between -90 and 90 degrees');
    assert(abs(longitude) <= 2 * pi, 'longitude must be between -360 and 360 degrees');
    assert(solar_constant > {0, 'W/m^2'}, 'solar_constant must be greater than 0 W/m^2');
    direction == [-west, cos(latitude) * north - sin(latitude) * across, sin(latitude) * north + cos(latitude) * across];
    elevation == asin(min(max(direction(3), -1), 1));
    azimuth == (if direction(1) < 0, 2 * pi + atan2(direction(1), direction(2)) else atan2(direction(1), direction(2)) end);
    strength == solar_constant / distance^2;
end
```

## `tilted_plane`

Light on a tilted plane
Finds the light that reaches a solar module from the direct light of the sun, the light of the sky and what
the ground throws back.

**Assumptions:** the sky is equally bright everywhere, and the ground is a level plane that reflects in all directions
(B. Y. H. Liu and R. C. Jordan, Solar Energy 7, 53, 1963). The glass reflects more of the direct light, the flatter
it arrives (A. F. Souka and H. H. Safwat, Solar Energy 10, 170, 1966).

**Equations:** with the angle a between the rays and the normal of the plane,
E = direct max(cos(a) - b\_0 (1 - cos(a)), 0) + diffuse (1 + cos(tilt))/2 + reflectance total (1 - cos(tilt))/2,
where total = direct max(sin(elevation), 0) + diffuse, and nothing direct arrives from below the horizon.
Energy: exchanges none; it is a signal.
Limits: the sky near the sun and the horizon is brighter in fact, so a plane that faces the sun gets some per cent more.

| Input | Unit | Meaning |
| --- | --- | --- |
| `direction` | `1 by 3 array` | Direction to the sun with its parts to east, north and up, S |
| `direct` | `W/m^2` | Direct light on a plane across the rays, Eb |
| `diffuse` | `W/m^2` | Light from the sky on a level plane, Ed |

| Output | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `tilt` | `35` | `deg` | Angle between the plane and the ground: 0 for a level one, 90 degrees for a wall |
| `facing` | `180` | `deg` | Direction to which it faces, from north over east: 180 degrees for south |
| `reflectance` | `0.2` |  | Share of the light that the ground reflects |
| `b_0` | `0.05` |  | Loss of the glass for flat rays, 0 without glass |

Equations:

```scape
intermediates(Access = private)
    c = if direction(3) > 0, sum(normal .* direction) else 0 end;
    total = direct * max(direction(3), 0) + diffuse;
end

equations
    assert(tilt >= 0 && tilt <= pi, 'tilt must be between 0 and 180 degrees');
    assert(reflectance >= 0 && reflectance <= 1, 'reflectance must be between 0 and 1');
    assert(b_0 >= 0 && b_0 < 1, 'b_0 must be 0 or more and less than 1');
    E == direct * max(c - b_0 * (1 - c), 0) + diffuse * (1 + cos(tilt)) / 2 + reflectance * total * (1 - cos(tilt)) / 2;
end
```
