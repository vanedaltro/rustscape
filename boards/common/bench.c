/* See bench.h. */

#include "bench.h"

/* How often an empty step is measured to find the cost of measuring. */
#define EMPTY_STEPS 100u
/* How often a counter is read before it counts as stopped. */
#define PATIENCE 100000u

typedef struct {
    uint32_t first;
    uint32_t smallest;
    uint32_t largest;
    uint64_t sum;
    unsigned int flags;
    size_t failed;
} result;

static unsigned int empty_step(void)
{
    return 0u;
}

/* The cycles of a step together with the cost of measuring. The difference is
   right even if the counter started again in between, once at most. */
static uint32_t measure(const bench_port *port, unsigned int (*step)(void), unsigned int *flags)
{
    uint32_t before, after;

    port->lock();
    before = port->cycles();
    *flags = step();
    after = port->cycles();
    port->unlock();
    return after - before;
}

/* The pointer is volatile so that the call is not left out. */
static uint32_t cost_of_measuring(const bench_port *port)
{
    unsigned int (*volatile step)(void) = empty_step;
    uint32_t smallest = UINT32_MAX;
    unsigned int flags;
    uint32_t k;

    for (k = 0; k < EMPTY_STEPS; k++) {
        const uint32_t cycles = measure(port, step, &flags);

        smallest = cycles < smallest ? cycles : smallest;
    }
    return smallest;
}

static int counter_runs(const bench_port *port)
{
    const uint32_t start = port->cycles();
    uint32_t k;

    for (k = 0; k < PATIENCE; k++) {
        if (port->cycles() != start) {
            return 1;
        }
    }
    return 0;
}

static result run(const bench_port *port, const bench_case *one, uint32_t cost)
{
    result found = {0u, UINT32_MAX, 0u, 0u, 0u, 0u};
    size_t next = 0;
    uint32_t n;

    one->init();
    for (n = 1; n <= one->steps; n++) {
        unsigned int flags = 0u;
        const uint32_t with_cost = measure(port, one->step, &flags);
        const uint32_t cycles = with_cost > cost ? with_cost - cost : 0u;

        found.first = n == 1 ? cycles : found.first;
        found.smallest = cycles < found.smallest ? cycles : found.smallest;
        found.largest = cycles > found.largest ? cycles : found.largest;
        found.sum += cycles;
        found.flags |= flags;
        for (; next < one->check_count && one->checks[next].step == n; next++) {
            const bench_check *check = &one->checks[next];
            const bench_real value = one->value(check->value);

            /* What is not a number fails too. */
            found.failed += value >= check->low && value <= check->high ? 0u : 1u;
        }
    }
    /* Checks after the last step could not be made. */
    found.failed += one->check_count - next;
    return found;
}

static void all_steps(const void *context)
{
    const bench_case *one = context;
    uint32_t n;

    one->init();
    for (n = 0; n < one->steps; n++) {
        (void)one->step();
    }
}

static void nothing(const void *context)
{
    (void)context;
}

static void write_number(const bench_port *port, uint64_t number)
{
    char digits[21];
    size_t at = sizeof digits - 1;

    digits[at] = '\0';
    do {
        digits[--at] = (char)('0' + (int)(number % 10u));
        number /= 10u;
    } while (number != 0u);
    port->write(&digits[at]);
}

static void write_entry(const bench_port *port, const char *name, uint64_t number)
{
    port->write(",\"");
    port->write(name);
    port->write("\":");
    write_number(port, number);
}

static void write_stack(const bench_port *port, const bench_case *one)
{
    size_t used, idle;

    if (port->stack_used == NULL) {
        port->write(",\"stack_bytes\":null");
        return;
    }
    idle = port->stack_used(nothing, NULL);
    used = port->stack_used(all_steps, one);
    write_entry(port, "stack_bytes", used > idle ? used - idle : 0u);
}

static int write_case(const bench_port *port, const bench_case *one, uint32_t cost)
{
    const result found = run(port, one, cost);
    const int good = found.failed == 0u && (found.flags & ~one->allowed_flags) == 0u;

    /* The names of cases are C names, which need no escapes. */
    port->write("{\"name\":\"");
    port->write(one->name);
    port->write("\"");
    write_entry(port, "steps", one->steps);
    write_entry(port, "step_nanoseconds", one->step_nanoseconds);
    write_entry(port, "first_cycles", found.first);
    write_entry(port, "smallest_cycles", one->steps == 0u ? 0u : found.smallest);
    write_entry(port, "mean_cycles",
        one->steps == 0u ? 0u : (found.sum + one->steps / 2u) / one->steps);
    write_entry(port, "largest_cycles", found.largest);
    write_stack(port, one);
    write_entry(port, "model_bytes", one->model_bytes);
    write_entry(port, "flags", found.flags);
    write_entry(port, "checks", one->check_count);
    write_entry(port, "failed_checks", found.failed);
    port->write(good ? ",\"good\":true}" : ",\"good\":false}");
    return good;
}

int bench_run(const bench_port *port, const bench_case *cases, size_t count)
{
    int good = counter_runs(port);
    uint32_t cost;
    size_t k;

    port->write("{\"rustscape_bench\":1,\"board\":\"");
    port->write(port->board);
    port->write("\",\"number\":\"" BENCH_NUMBER "\"");
    write_entry(port, "cycles_per_second", port->cycles_per_second);
    if (!good) {
        port->write(",\"error\":\"the counter of cycles does not run\",\"good\":false}\n");
        return 0;
    }
    cost = cost_of_measuring(port);
    write_entry(port, "removed_cycles", cost);
    port->write(",\"cases\":[");
    for (k = 0; k < count; k++) {
        port->write(k == 0u ? "" : ",");
        good &= write_case(port, &cases[k], cost);
    }
    port->write(good ? "],\"good\":true}\n" : "],\"good\":false}\n");
    return good;
}
