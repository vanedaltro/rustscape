# Design

## Goals / Non-Goals

**Goals:**

- The model file of the healthy machine stays as it is.
- A fault that is not used costs nothing: it is not a part of the compiled model.

**Non-Goals:**

- Probabilities of failure and the calculation of safety levels. Other programs can take the table of a study.
- The syntax or the names of faults in other products.

## Decisions

- **The part states the fault,** because only its author knows which equations change. A connection can open or touch another without any statement.
- **A fault is chosen before the model is compiled,** and starts during the run as an event. Calls from outside can start only faults that were chosen.
- **Faults are an addition of Scape** and are refused in `.ssc` files.

## Risks / Trade-offs

- A sudden fault can make a model stiff or leave it without a solution, such as an ideal source with a short circuit. The error has to name the fault.
- An open connection can leave a network without a reference. The compiler has to say so, or give the loose part a path that the guide names.
