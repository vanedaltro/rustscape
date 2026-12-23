# Design

## Context

Depends on `add-foundation-library` and, for coupled testing, `add-analysis-suite`. Fluid domains carry several quantities per connection, and transported quantities depend on flow direction.

## Goals / Non-Goals

**Goals:**

- Mass and energy close at every junction, including at zero flow and during reversal.

**Non-Goals:**

- Computational fluid dynamics, combustion chemistry and detailed water hammer beyond segmented pipes.

## Decisions

- **Smoothed upwinding with a diffusion term near zero flow.** Pure switching causes event chatter; smoothing keeps Jacobians useful.
- **Tabulated properties with bicubic interpolation in pressure and internal energy for two-phase flow.** Direct equations of state are too slow inside Newton iterations and awkward at saturation.
- **Tables generated from published correlations by a tool in this repository.** Commercial property data and their documentation are not copied. CoolProp (MIT) is a cross-check.
- **Leaving the validity range is an error by default,** with optional clamping and warnings.
- **Energy audits use the energy-flow variable, not across times through.** Pressure times mass flow is not power, so the generic audit would be wrong here.
- **Components with volume act as pressure references,** so a circuit needs at least one volume and no explicit ground.
- **Finite-volume pipes with selectable segments** cover both simple and dynamic use.

## Risks / Trade-offs

- [Small volumes make very stiff systems] → scaling per domain and a diagnostic for extreme compliance ratios.
- [Phase-change discontinuities] → smoothing range around saturation, documented and adjustable.
