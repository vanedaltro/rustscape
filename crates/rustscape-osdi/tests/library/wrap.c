/* Gives a library in version 0.3 of the interface, at the path INNER, the form
 * of version 0.4 or 0.5. The model code is that of the compiler; what the later
 * versions add is made here: sizes, the marks of given parameters and the kinds
 * of noise. The library must have one model. FALLING names, between commas, its
 * sources of flicker noise. */
#include "interface.h"
#include <dlfcn.h>

PUBLIC uint32_t OSDI_VERSION_MAJOR = 0;
PUBLIC uint32_t OSDI_VERSION_MINOR = MINOR;
PUBLIC uint32_t OSDI_DESCRIPTOR_SIZE = sizeof(Descriptor);
PUBLIC uint32_t OSDI_NUM_DESCRIPTORS = 0;
PUBLIC Descriptor OSDI_DESCRIPTORS[1];
PUBLIC void (*osdi_log)(void *, char *, uint32_t);
PUBLIC uint32_t OSDI_LIM_TABLE_LEN = 0;
PUBLIC Limiter OSDI_LIM_TABLE[16];

static Old *inner;
static Limiter *inner_limiters;

static void log_too(void *handle, char *text, uint32_t level) {
    if (osdi_log) osdi_log(handle, text, level);
}
static void *access(void *device, void *model, uint32_t id, uint32_t how) {
    void *place = inner->access(device, model, id, how);
    if (place && how & SET && id < inner->parameter_count) {
        if (how & INSTANCE) ((char *)device)[inner->instance_size + id] = 1;
        else ((char *)model)[inner->model_size + id] = 1;
    }
    return place;
}
static uint32_t given_in_model(void *model, uint32_t id) {
    return (uint32_t)((char *)model)[inner->model_size + id];
}
static uint32_t given_in_device(void *device, uint32_t id) {
    return (uint32_t)((char *)device)[inner->instance_size + id];
}
static uint32_t evaluate(void *handle, void *device, void *model, Question *question) {
    for (uint32_t k = 0; k < OSDI_LIM_TABLE_LEN; k++)
        inner_limiters[k].function = OSDI_LIM_TABLE[k].function;
    return inner->evaluate(handle, device, model, question);
}

__attribute__((constructor)) static void wrap(void) {
    void *library = dlopen(INNER, RTLD_NOW | RTLD_LOCAL);
    if (!library) {
        fprintf(stderr, "%s\n", dlerror());
        return;
    }
    uint32_t *major = dlsym(library, "OSDI_VERSION_MAJOR");
    uint32_t *minor = dlsym(library, "OSDI_VERSION_MINOR");
    if (!major || !minor || *major != 0 || *minor != 3) return;
    void **log = dlsym(library, "osdi_log");
    if (log) *log = (void *)log_too;
    uint32_t *limiters = dlsym(library, "OSDI_LIM_TABLE_LEN");
    if (limiters && *limiters && *limiters <= 16) {
        OSDI_LIM_TABLE_LEN = *limiters;
        inner_limiters = dlsym(library, "OSDI_LIM_TABLE");
        memcpy(OSDI_LIM_TABLE, inner_limiters, *limiters * sizeof(Limiter));
    }
    inner = dlsym(library, "OSDI_DESCRIPTORS");
    Descriptor *own = &OSDI_DESCRIPTORS[0];
    own->old = *inner;
    own->old.access = access;
    own->old.evaluate = evaluate;
    own->old.instance_size += inner->parameter_count;
    own->old.model_size += inner->parameter_count;
    own->is_given_in_model = given_in_model;
    own->is_given_in_instance = given_in_device;
    own->noise_kinds = calloc(inner->noise_count + 1, sizeof(uint32_t));
    for (uint32_t k = 0; k < inner->noise_count; k++) {
        char name[200];
        snprintf(name, sizeof name, ",%s,", inner->noise[k].name);
        own->noise_kinds[k] = strstr("," FALLING ",", name) ? 1 : WHITE;
    }
#if MINOR >= 5
    own->flags = 1;
#endif
    OSDI_NUM_DESCRIPTORS = 1;
}
