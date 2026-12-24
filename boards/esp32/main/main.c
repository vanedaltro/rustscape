/* Runs the cases on the second core of an ESP32 or ESP32-S3. */

#include <stdio.h>

#include "esp_clk_tree.h"
#include "esp_cpu.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "sdkconfig.h"

#include "bench.h"
#include "cases.h"

/* The first core handles timers and most interrupts. */
#define CORE 1
#define PRIORITY (configMAX_PRIORITIES - 2)
#define STACK_BYTES 16384u

static StackType_t runner_stack[STACK_BYTES / sizeof(StackType_t)];
static StackType_t probe_stack[STACK_BYTES / sizeof(StackType_t)];
static StaticTask_t runner_task, probe_task;
static portMUX_TYPE guard = portMUX_INITIALIZER_UNLOCKED;

static uint32_t cycles(void)
{
    return (uint32_t)esp_cpu_get_cycle_count();
}

static void lock(void)
{
    portENTER_CRITICAL(&guard);
}

static void unlock(void)
{
    portEXIT_CRITICAL(&guard);
}

static void write_text(const char *text)
{
    fputs(text, stdout);
}

typedef struct {
    void (*work)(const void *context);
    const void *context;
    TaskHandle_t waiting;
    size_t used;
} probe;

static void run_probe(void *argument)
{
    probe *one = argument;

    one->work(one->context);
    /* FreeRTOS fills a new stack with a pattern and looks how much is left. */
    one->used = sizeof probe_stack - (size_t)uxTaskGetStackHighWaterMark(NULL) * sizeof(StackType_t);
    xTaskNotifyGive(one->waiting);
    /* The waiting task deletes this one, so that its memory is free again. */
    vTaskSuspend(NULL);
}

static size_t stack_used(void (*work)(const void *context), const void *context)
{
    probe one = {work, context, xTaskGetCurrentTaskHandle(), 0u};
    TaskHandle_t task = xTaskCreateStaticPinnedToCore(run_probe, "probe",
        sizeof probe_stack / sizeof(StackType_t), &one, PRIORITY, probe_stack, &probe_task, CORE);

    ulTaskNotifyTake(pdTRUE, portMAX_DELAY);
    vTaskDelete(task);
    return one.used;
}

static void run_all(void *argument)
{
    uint32_t clock = 0u;
    bench_port port = {
        CONFIG_IDF_TARGET, 0u, cycles, lock, unlock, write_text, stack_used,
    };

    (void)argument;
    ESP_ERROR_CHECK(esp_clk_tree_src_get_freq_hz(SOC_MOD_CLK_CPU,
        ESP_CLK_TREE_SRC_FREQ_PRECISION_EXACT, &clock));
    port.cycles_per_second = clock;
    for (;;) {
        /* Again and again, for a terminal that is opened late. */
        (void)bench_run(&port, bench_cases, bench_case_count);
        fflush(stdout);
        vTaskDelay(pdMS_TO_TICKS(5000));
    }
}

void app_main(void)
{
    xTaskCreateStaticPinnedToCore(run_all, "bench", sizeof runner_stack / sizeof(StackType_t), NULL,
        PRIORITY, runner_stack, &runner_task, CORE);
}
