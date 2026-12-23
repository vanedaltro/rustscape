# Compatibility report

Platform: test-platform

## First area

| Feature | Status | Cases passing | Notes |
|---|---|---|---|
| Alpha | supported | 2/2 |  |
| Beta | partial | 1/2 |  |

## Second area

| Feature | Status | Cases passing | Notes |
|---|---|---|---|
| Gamma | unsupported | 0/1 |  |
| Delta | unverified | 0/1 |  |
| Epsilon | unverified | 0/0 |  |

## Cases

- `ramp-drift`: failed; `x` at t = 1.5: expected 3, got 3.25 (allowed difference 4.000e-3)
- `ramp-pass`: passed; largest error 1.000e-3 in `x` at t = 1
- `step-pass`: passed; largest error 0.000e0 in `y` at t = 0
- `unsupported-model`: not run; no engine supports this model yet
