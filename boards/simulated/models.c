/* Runs the cases for boards on a computer, to check their results. The times
   mean nothing: the clock only counts how often it is read. */

#include <stdio.h>

#include "bench.h"
#include "cases.h"

static uint32_t cycles(void)
{
    static uint32_t now;

    return now++;
}

static void nothing(void)
{
}

static void write_text(const char *text)
{
    fputs(text, stdout);
}

int main(void)
{
    const bench_port port = {"simulated", 1u, cycles, nothing, nothing, write_text, NULL};

    return bench_run(&port, bench_cases, bench_case_count) ? 0 : 1;
}
