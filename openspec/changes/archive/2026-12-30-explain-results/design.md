# Design

## Context

`explain_start` names the equations and initial values that conflict. `profile` counts steps, rejected steps, iterations and events by component for a whole run. The compiler knows which equation determines which variable, and where it stands in the text, also after it has simplified the model.

## Goals / Non-Goals

**Goals:**

- The answer to "why" is a short list with the strongest cause first, and not all equations.
- Every number of an explanation can be checked against the run.

**Non-Goals:**

- Advice on how to change the design. The search for the best design does that.
- Explanations of digital programs. Their waveforms show each change already.
- Sentences by a language model. The texts follow from the equations.

## Decisions

- **A question is answered by a second run up to the moment.** Runs are repeatable to the last bit, so ordinary runs need no records and get no slower. Inputs that changed during the run are repeated as they were.
- **Two kinds of answer for a value.** At a moment, the terms of the equation that determines the variable, with their values. Over a span, how much the change of each state, input and event contributed to the change of the variable.
- **Contributions add up.** They come from the linear model at the solver's steps, summed over the span. What is left over is shown as such, and a large remainder is said first.
- **Following a cause is a click.** Each cause is a variable, an event or an input, which can be asked about in turn. The first answer stays short that way.
- **An event is a cause by its condition.** Only conditions on which the variable depends at that moment count, and those that change together are named together. If an input causes the event, the change counts for the input. States that were changing when the span began are causes too, since what made them change lies before it.
- **Loops are named as loops.** Where variables determine each other, as in a network, the answer names the group and the part in it with the largest contribution, and does not claim an order.
- **A slow stretch** uses the counts of the profile, kept by time: which variable limited the steps, which event came again and again, and which iterations failed.

## Risks / Trade-offs

- An equation that the compiler made from several is hard to read. The answer shows the lines of the text that it came from.
- Contribution is not the only meaning of cause. The documentation says which one is meant, with an example where another view would differ.
- The browser engine is close to its limit of size. With explanations the larger engine had 2,730,966 bytes with gzip, and it may have 2,700,000. So they have a file of their own, `run/why.wasm`, which is loaded for the first such question and by nothing else, as radio circuits have theirs.
- A change over a span needs a record of every step. More than 1 GiB of it, or 256 MB in a browser, is refused with `too-large` and the advice to ask about a shorter span.
