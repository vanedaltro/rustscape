/* Small models with known behaviour. The test program compiles this file once
 * for each version of the interface, and with FLAW for libraries that are wrong
 * in one way. MARK is a file that appears when the library is loaded. */
#include "interface.h"

#ifndef MAJOR
#define MAJOR 0
#endif
#ifndef FLAW
#define FLAW 0
#endif

PUBLIC void (*osdi_log)(void *, char *, uint32_t);
double junction_limit; /* So that the compiler keeps the table. */
PUBLIC uint32_t OSDI_LIM_TABLE_LEN = 1;
#if FLAW == 1
PUBLIC Limiter OSDI_LIM_TABLE[1] = {{"mylim", 2, NULL}};
#else
PUBLIC Limiter OSDI_LIM_TABLE[1] = {{"pnjlim", 2, NULL}};
#endif

#ifdef MARK
__attribute__((constructor)) static void leave_a_trace(void) {
    FILE *file = fopen(MARK, "w");
    if (file) fclose(file);
}
#endif

/* All models share these. */
#define NODES 5
#define SLOPES 16
typedef struct {
    double number[12];
    int32_t whole;
    char *text;
    double list[3];
    uint32_t given;
} Values;
typedef struct {
    uint32_t map[NODES];
    double *resistive[SLOPES], *reactive[SLOPES];
    bool collapsed[2];
    uint32_t states[1];
    double flow[NODES], charge[NODES], conductance[SLOPES], capacitance[SLOPES];
    double step, time, longest, power[3], result[2];
    int32_t count;
    double temperature;
    uint32_t terminals;
    Values own;
} Device;
typedef struct { Values own; } Shared;

typedef struct { uint32_t parameters, instances, slopes, nodes; const Value *values; } Shape;

/* Where a parameter is: first the numbers, then the whole one, the text and the
 * list, by its type. */
static void *place(const Shape *shape, void *device, void *shared, uint32_t id, uint32_t access) {
    if (id >= shape->parameters) {
        Device *own = device;
        uint32_t k = id - shape->parameters;
        return (shape->values[id].flags & 3) == WHOLE ? (void *)&own->count : &own->result[k];
    }
    Values *own = id < shape->instances ? &((Device *)device)->own : &((Shared *)shared)->own;
#if FLAW == 2
    if (id >= shape->instances) return &junction_limit;
#endif
    if (access & SET) own->given |= 1u << id;
    if (shape->values[id].length) return own->list;
    switch (shape->values[id].flags & 3) {
    case WHOLE: return &own->whole;
    case TEXT: return &own->text;
    default: return &own->number[id];
    }
}
static uint32_t given_shared(void *shared, uint32_t id) {
#if FLAW == 3
    return 0;
#endif
    return ((Shared *)shared)->own.given >> id & 1;
}
static uint32_t given_device(void *device, uint32_t id) {
    return ((Device *)device)->own.given >> id & 1;
}
static void number(Values *own, uint32_t id, double usual) {
    if (!(own->given >> id & 1) && own->number[id] == 0) own->number[id] = usual;
}
static void wrong(Answer *answer, uint32_t id) {
    answer->errors = realloc(answer->errors, (answer->count + 1) * sizeof(Error));
    answer->errors[answer->count++] = (Error){1, id};
}
static void say(uint32_t level, const char *format, double value) {
    char *text = malloc(200);
    snprintf(text, 200, format, value);
    if (osdi_log) osdi_log(NULL, text, level);
}
static double *ask(Simulator *simulator, const char *name) {
    for (int k = 0; simulator->names[k]; k++)
        if (!strcmp(simulator->names[k], name)) return &simulator->values[k];
    return NULL;
}
static void residuals(Device *own, const double *from, double *to, uint32_t nodes) {
    for (uint32_t k = 0; k < nodes; k++) to[own->map[k]] += from[k];
}
static double volts(Device *own, Question *question, int node) {
    return question->unknowns[own->map[node]];
}
static double thermal(double temperature) {
    return 1.380649e-23 * temperature / 1.602176634e-19;
}

#define NAME(text) (char *[]){text}
#define AT(field) offsetof(Device, field)
#define PLACE(k) (uint32_t)(AT(reactive) + (k) * sizeof(double *))
#define BOTH(k, a, b) {{a, b}, PLACE(k), RESISTIVE | REACTIVE}
#define STATIC(k, a, b) {{a, b}, NONE, RESISTIVE}
#define NODE(name, unit, flow) {name, unit, flow, {NONE, NONE, NONE, NONE}, false}
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

/* The functions of a model, whose own are `prepare_x`, `start_x` and `eval_x`. */
#define FUNCTIONS(x)                                                                              \
    static const Shape shape_##x = {COUNT(values_##x) - RESULTS_##x, INSTANCES_##x,               \
                                    COUNT(slopes_##x), COUNT(nodes_##x), values_##x};             \
    static void *access_##x(void *device, void *shared, uint32_t id, uint32_t access) {           \
        return place(&shape_##x, device, shared, id, access);                                     \
    }                                                                                             \
    static void resistive_##x(void *device, void *shared, double *to) {                           \
        (void)shared;                                                                             \
        residuals(device, ((Device *)device)->flow, to, COUNT(nodes_##x));                        \
    }                                                                                             \
    static void reactive_##x(void *device, void *shared, double *to) {                            \
        (void)shared;                                                                             \
        residuals(device, ((Device *)device)->charge, to, COUNT(nodes_##x));                      \
    }                                                                                             \
    static void conductances_##x(void *device, void *shared) {                                    \
        (void)shared;                                                                             \
        Device *own = device;                                                                     \
        for (size_t k = 0; k < COUNT(slopes_##x); k++) *own->resistive[k] += own->conductance[k]; \
    }                                                                                             \
    static void capacitances_##x(void *device, void *shared, double factor) {                     \
        (void)shared;                                                                             \
        Device *own = device;                                                                     \
        for (size_t k = 0; k < COUNT(slopes_##x); k++)                                            \
            if (slopes_##x[k].reactive != NONE) *own->reactive[k] += factor * own->capacitance[k];\
    }

/* What all descriptions have in common. */
#define COMMON(x)                                                                                 \
    .name = #x, .node_count = COUNT(nodes_##x), .terminal_count = TERMINALS_##x,                  \
    .nodes = nodes_##x, .slope_count = COUNT(slopes_##x), .slopes = slopes_##x,                   \
    .collapsed = AT(collapsed), .parameter_count = COUNT(values_##x) - RESULTS_##x,               \
    .instance_parameter_count = INSTANCES_##x, .result_count = RESULTS_##x, .values = values_##x, \
    .node_mapping = AT(map), .slope_pointers = AT(resistive), .state_numbers = AT(states),        \
    .instance_size = sizeof(Device), .model_size = sizeof(Shared), .access = access_##x,          \
    .setup_model = prepare_##x, .setup_instance = start_##x, .evaluate = eval_##x,                \
    .load_residual_resistive = resistive_##x, .load_residual_reactive = reactive_##x,             \
    .load_slopes_resistive = conductances_##x, .load_slopes_reactive = capacitances_##x

/* --- A junction with a resistance in series, whose node disappears without it.
 * i = m is (exp(v / (n vt)) - 1), q = m (cj v + tt i). */

static Node nodes_diode[] = {NODE("a", "V", "A"), NODE("c", "V", "A"), NODE("inner", "V", "A")};
static Slope slopes_diode[] = {STATIC(0, 0, 0), STATIC(1, 0, 2), STATIC(2, 2, 0), BOTH(3, 2, 2),
                               BOTH(4, 2, 1),   BOTH(5, 1, 2),   BOTH(6, 1, 1)};
static Value values_diode[] = {
    {(char *[]){"$mfactor", "m"}, 1, "number of parallel devices", "", REAL | OF_INSTANCE, 0},
    {NAME("is"), 0, "saturation current", "A", REAL, 0},
    {NAME("n"), 0, "emission coefficient", "", REAL, 0},
    {NAME("rs"), 0, "resistance in series", "Ohm", REAL, 0},
    {NAME("cj"), 0, "capacitance", "F", REAL, 0},
    {NAME("tt"), 0, "transit time", "s", REAL, 0},
    {NAME("kf"), 0, "flicker noise", "", REAL, 0},
    {NAME("id"), 0, "current", "A", REAL | RESULT, 0},
    {NAME("evaluations"), 0, "", "", WHOLE | RESULT, 0},
};
enum { INSTANCES_diode = 1, RESULTS_diode = 2, TERMINALS_diode = 2 };
static Source noise_diode[] = {
    {"rs", {0, 2}}, {"id", {2, 1}}, {"flicker", {2, 1}}};
#if FLAW == 4
static uint32_t kinds_diode[] = {WHITE, WHITE, TABLE};
#else
static uint32_t kinds_diode[] = {WHITE, WHITE, FLICKER};
#endif
static Pair collapsible_diode[] = {{2, 0}};
#if FLAW == 5
static Pair pairs_of_nothing[] = {{7, 0}};
#endif

static void prepare_diode(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator;
    Values *own = &((Shared *)shared)->own;
#if FLAW == 20
    number(own, 2, 20);
#endif
    number(own, 1, 1e-14), number(own, 2, 1), number(own, 3, 0);
    number(own, 4, 0), number(own, 5, 0), number(own, 6, 0);
    if (!(own->number[1] > 0)) wrong(answer, 1);
    if (!(own->number[2] >= 0.1 && own->number[2] <= 10)) wrong(answer, 2);
    if (own->number[3] < 0) wrong(answer, 3);
}
static void start_diode(void *handle, void *device, void *shared, double temperature,
                        uint32_t terminals, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator;
    Device *own = device;
    number(&own->own, 0, 1);
    if (!(own->own.number[0] > 0)) wrong(answer, 0);
    own->temperature = temperature;
    own->terminals = terminals;
    own->collapsed[0] = ((Shared *)shared)->own.number[3] == 0;
#if FLAW == 6
    memset(own + 1, 1, 8);
#endif
}
static uint32_t eval_diode(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    const double *p = ((Shared *)shared)->own.number;
    double many = own->own.number[0], vt = p[2] * thermal(own->temperature);
    double v = volts(own, question, 2) - volts(own, question, 1);
    if (question->flags & LIMIT) {
        double critical = vt * log(vt / (sqrt(2) * p[1]));
        bool changed = false;
        typedef double (*Function)(bool, bool *, double, double, double, double);
        double old = question->states[own->states[0]];
        v = ((Function)OSDI_LIM_TABLE[0].function)(question->flags & LIMIT_START, &changed, v, old,
                                                   vt, critical);
        question->next_states[own->states[0]] = v;
    }
    double x = v / vt, grown = x < 80 ? exp(x) : exp(80) * (x - 79);
    double id = many * p[1] * (grown - 1) + 1e-12 * many * v;
    double g = many * p[1] * (x < 80 ? grown : exp(80)) / vt + 1e-12 * many;
    double gs = p[3] > 0 ? many / p[3] : 0;
    double is = gs * (volts(own, question, 0) - volts(own, question, 2));
    own->flow[0] = is, own->flow[2] = id - is, own->flow[1] = -id;
    double q = many * p[4] * v + p[5] * id, c = many * p[4] + p[5] * g;
    own->charge[0] = 0, own->charge[2] = q, own->charge[1] = -q;
    double *s = own->conductance, *t = own->capacitance;
    s[0] = gs, s[1] = -gs, s[2] = -gs, s[3] = g + gs, s[4] = -g, s[5] = -g, s[6] = g;
    t[3] = c, t[4] = -c, t[5] = -c, t[6] = c;
    double electron = 1.602176634e-19;
    own->power[0] = 4 * electron * thermal(own->temperature) * gs;
    own->power[1] = 2 * electron * fabs(id);
    own->power[2] = p[6] * fabs(id);
    own->result[0] = id;
    own->count = own->count + 1;
    return 0;
}
static void load_noise_diode(void *device, void *shared, double frequency, double *to) {
    (void)shared;
    Device *own = device;
    to[0] = own->power[0], to[1] = own->power[1], to[2] = own->power[2] / pow(frequency, 1.2);
}
FUNCTIONS(diode)

/* --- A transistor with a smooth law. With f(x) = ln(1 + exp(x / 2))^2 and the
 * pinch-off voltage vp = (vgb - vto) / n, its current is
 * 2 n kp w/l vt^2 (f((vp - vsb) / vt) - f((vp - vdb) / vt)). Its charges are
 * those of the gate against the channel and the bulk. */

static Node nodes_transistor[] = {NODE("d", "V", "A"), NODE("g", "V", "A"), NODE("s", "V", "A"),
                                  NODE("b", "V", "A")};
static Slope slopes_transistor[] = {
    BOTH(0, 0, 0), BOTH(1, 0, 1),  BOTH(2, 0, 2),  BOTH(3, 0, 3), BOTH(4, 1, 0),  BOTH(5, 1, 1),
    BOTH(6, 1, 2), BOTH(7, 1, 3),  BOTH(8, 2, 0),  BOTH(9, 2, 1), BOTH(10, 2, 2), BOTH(11, 2, 3),
    BOTH(12, 3, 0), BOTH(13, 3, 1), BOTH(14, 3, 2), BOTH(15, 3, 3)};
static Value values_transistor[] = {
    {NAME("w"), 0, "width", "m", REAL | OF_INSTANCE, 0},
    {NAME("l"), 0, "length", "m", REAL | OF_INSTANCE, 0},
    {NAME("vto"), 0, "threshold voltage", "V", REAL, 0},
    {NAME("kp"), 0, "transconductance", "A/V^2", REAL, 0},
    {NAME("n"), 0, "slope factor", "", REAL, 0},
    {NAME("cox"), 0, "capacitance of the oxide", "F/m^2", REAL, 0},
};
enum { INSTANCES_transistor = 2, RESULTS_transistor = 0, TERMINALS_transistor = 4 };

static void prepare_transistor(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator, (void)answer;
    Values *own = &((Shared *)shared)->own;
    number(own, 2, 0.5), number(own, 3, 2e-4), number(own, 4, 1.3), number(own, 5, 5e-3);
}
static void start_transistor(void *handle, void *device, void *shared, double temperature,
                             uint32_t terminals, Simulator *simulator, Answer *answer) {
    (void)handle, (void)shared, (void)terminals, (void)simulator, (void)answer;
    Device *own = device;
    number(&own->own, 0, 1e-6), number(&own->own, 1, 1e-6);
    own->temperature = temperature;
}
static double grown(double x, double *slope) {
    double root = x > 100 ? x / 2 : log1p(exp(x / 2));
    *slope = root / (1 + exp(-x / 2));
    return root * root;
}
static uint32_t eval_transistor(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    const double *p = ((Shared *)shared)->own.number, *size = own->own.number;
    double vt = thermal(own->temperature), n = p[4];
    double vb = volts(own, question, 3), vd = volts(own, question, 0) - vb;
    double vg = volts(own, question, 1) - vb, vs = volts(own, question, 2) - vb;
    double factor = 2 * n * p[3] * size[0] / size[1] * vt * vt, vp = (vg - p[2]) / n;
    double df, dr, forward = grown((vp - vs) / vt, &df), reverse = grown((vp - vd) / vt, &dr);
    double id = factor * (forward - reverse);
    double gd = factor * dr / vt, gs = -factor * df / vt, gm = factor * (df - dr) / (vt * n);
    double c = p[5] * size[0] * size[1];
    /* Half of the channel follows each end; the charge grows with its square. */
    double qs = -c * ((vg - vs) / 2 + (vg - vs) * (vg - vs) / 20);
    double qd = -c * ((vg - vd) / 2 + (vg - vd) * (vg - vd) / 20);
    double qb = -c * vg / 10;
    double cs = c * (0.5 + (vg - vs) / 10), cd = c * (0.5 + (vg - vd) / 10), cb = c / 10;
    double flow[4] = {id, 0, -id, 0}, charge[4] = {qd, -qd - qs - qb, qs, qb};
    double g[4][4] = {{gd, gm, gs, -gd - gm - gs}, {0}, {-gd, -gm, -gs, gd + gm + gs}, {0}};
    double t[4][4] = {{cd, -cd, 0, 0},
                      {-cd, cd + cs + cb, -cs, -cb},
                      {0, -cs, cs, 0},
                      {0, -cb, 0, cb}};
    for (int a = 0; a < 4; a++) {
        own->flow[a] = flow[a], own->charge[a] = charge[a];
        for (int b = 0; b < 4; b++)
            own->conductance[4 * a + b] = g[a][b], own->capacitance[4 * a + b] = t[a][b];
    }
    return 0;
}
FUNCTIONS(transistor)

/* --- A resistance that gets warm. Without a third node, the heat stays inside:
 * then its temperature rises by the power times rth. */

static Node nodes_heater[] = {NODE("p", "V", "A"), NODE("n", "V", "A"), NODE("dt", "K", "W")};
static Slope slopes_heater[] = {STATIC(0, 0, 0), STATIC(1, 0, 1), STATIC(2, 0, 2),
                                STATIC(3, 1, 0), STATIC(4, 1, 1), STATIC(5, 1, 2),
                                STATIC(6, 2, 0), STATIC(7, 2, 1), BOTH(8, 2, 2)};
static Value values_heater[] = {{NAME("r"), 0, "", "Ohm", REAL, 0},
                                {NAME("rth"), 0, "", "K/W", REAL, 0},
                                {NAME("cth"), 0, "", "J/K", REAL, 0},
                                {NAME("tc"), 0, "", "1/K", REAL, 0}};
enum { INSTANCES_heater = 0, RESULTS_heater = 0, TERMINALS_heater = 3 };
static void prepare_heater(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator, (void)answer;
    Values *own = &((Shared *)shared)->own;
    number(own, 0, 100), number(own, 1, 50), number(own, 2, 1e-3), number(own, 3, 0.01);
}
static void start_heater(void *handle, void *device, void *shared, double temperature,
                         uint32_t terminals, Simulator *simulator, Answer *answer) {
    (void)handle, (void)shared, (void)temperature, (void)simulator, (void)answer;
    ((Device *)device)->terminals = terminals;
}
static uint32_t eval_heater(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    const double *p = ((Shared *)shared)->own.number;
    double v = volts(own, question, 0) - volts(own, question, 1), t = volts(own, question, 2);
    double g = 1 / (p[0] * (1 + p[3] * t)), dg = -g * p[3] / (1 + p[3] * t);
    double out = own->terminals < 3 ? 1 / p[1] : 0;
    own->flow[0] = g * v, own->flow[1] = -g * v, own->flow[2] = out * t - g * v * v;
    own->charge[2] = p[2] * t, own->capacitance[8] = p[2];
    double s[9] = {g,  -g,         dg * v,    -g, g, -dg * v,
                   -2 * g * v, 2 * g * v, out - dg * v * v};
    memcpy(own->conductance, s, sizeof s);
    return 0;
}
FUNCTIONS(heater)

/* --- An inductance, whose current is an unknown of its own. */

static Node nodes_coil[] = {NODE("p", "V", "A"), NODE("n", "V", "A"),
                            {"flow(br)", "A", "V", {NONE, NONE, NONE, NONE}, true}};
static Slope slopes_coil[] = {STATIC(0, 0, 2), STATIC(1, 1, 2), STATIC(2, 2, 0), STATIC(3, 2, 1),
                              {{2, 2}, PLACE(4), REACTIVE}};
static Value values_coil[] = {{NAME("l"), 0, "", "H", REAL, 0}};
enum { INSTANCES_coil = 0, RESULTS_coil = 0, TERMINALS_coil = 2 };
static void prepare_coil(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator, (void)answer;
    number(&((Shared *)shared)->own, 0, 1e-3);
}
#define start_coil start_heater
static uint32_t eval_coil(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    double l = ((Shared *)shared)->own.number[0], i = volts(own, question, 2);
    own->flow[0] = i, own->flow[1] = -i;
    own->flow[2] = volts(own, question, 0) - volts(own, question, 1);
    own->charge[2] = -l * i, own->capacitance[4] = -l;
    double s[5] = {1, -1, 1, -1, 0};
    memcpy(own->conductance, s, sizeof s);
    return 0;
}
FUNCTIONS(coil)

/* --- A conductance that talks. It says when its voltage is above `loud`, and
 * ends the run in the way that `mode` names above `limit`. With the text
 * `time`, its conductance is that of the present time. */

static Node nodes_talker[] = {NODE("p", "V", "A"), NODE("n", "V", "A")};
static Slope slopes_talker[] = {STATIC(0, 0, 0), STATIC(1, 0, 1), STATIC(2, 1, 0),
                                STATIC(3, 1, 1)};
static Value values_talker[] = {{NAME("g"), 0, "", "S", REAL, 0},
                                {NAME("limit"), 0, "", "V", REAL, 0},
                                {NAME("loud"), 0, "", "V", REAL, 0},
                                {NAME("step"), 0, "", "s", REAL, 0},
                                {NAME("ends"), 0, "", "", WHOLE, 0},
                                {NAME("mode"), 0, "", "", TEXT, 0},
#if FLAW == 19
                                {NAME("factors"), 0, "", "", REAL, 1 << 20}};
#else
                                {NAME("factors"), 0, "", "", REAL, 3}};
#endif
enum { INSTANCES_talker = 0, RESULTS_talker = 0, TERMINALS_talker = 2 };
static void prepare_talker(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle;
    Values *own = &((Shared *)shared)->own;
    number(own, 0, 1e-3), number(own, 1, INFINITY), number(own, 2, INFINITY);
    number(own, 3, INFINITY);
    if (!(own->given >> 5 & 1)) own->text = "plain";
    if (!(own->given >> 6 & 1)) own->list[0] = own->list[1] = own->list[2] = 1;
    if (!strcmp(own->text, "refuse")) say(5, "there is no such device\n", 0), answer->flags |= FATAL;
    if (!strcmp(own->text, "ask")) {
        double *value = ask(simulator, "gmin");
        if (value) own->number[0] = *value;
        else say(5, "unknown $simparam gmin", 0), answer->flags |= FATAL;
    }
}
static void start_talker(void *handle, void *device, void *shared, double temperature,
                         uint32_t terminals, Simulator *simulator, Answer *answer) {
    (void)handle, (void)device, (void)terminals, (void)simulator, (void)answer;
    if (!strcmp(((Shared *)shared)->own.text, "warm")) say(3, "%g K is warm\n", temperature);
}
static uint32_t eval_talker(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    Values *p = &((Shared *)shared)->own;
    double v = volts(own, question, 0) - volts(own, question, 1);
    double g = p->number[0] * p->list[0] * p->list[1] * p->list[2];
    if (!strcmp(p->text, "time")) g *= question->time;
    if (!strcmp(p->text, "small") && question->flags & FOR_AC && !(question->flags & FOR_STATIC))
        g *= 2;
    if (!strcmp(p->text, "start") && question->flags & FOR_STATIC) g *= 2;
    own->step = p->number[3];
    own->flow[0] = g * v, own->flow[1] = -g * v;
    double s[4] = {g, -g, -g, g};
    memcpy(own->conductance, s, sizeof s);
    if (v > p->number[2]) say(1, "%g V\n", v);
    if (v > p->number[1]) {
        if (p->whole == FATAL) say(5, "%.1f V is too much\n", v);
        return (uint32_t)p->whole;
    }
    return 0;
}
FUNCTIONS(talker)

#if MINOR >= 5
/* --- A line: its output follows the input after a time, behind 1 Ohm. */

static Node nodes_line[] = {NODE("in", "V", "A"), NODE("out", "V", "A"), NODE("late", "V", "A")};
static Slope slopes_line[] = {STATIC(0, 1, 1), STATIC(1, 1, 2)};
static Value values_line[] = {{NAME("td"), 0, "", "s", REAL, 0}};
enum { INSTANCES_line = 0, RESULTS_line = 0, TERMINALS_line = 2 };
static Delay delays_line[] = {{0, 2, AT(time), NONE}};
static void prepare_line(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator, (void)answer;
    number(&((Shared *)shared)->own, 0, 1e-3);
}
#define start_line start_heater
static uint32_t eval_line(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    own->time = ((Shared *)shared)->own.number[0];
    own->flow[1] = volts(own, question, 1) - volts(own, question, 2);
    own->conductance[0] = 1, own->conductance[1] = -1;
    return 0;
}
FUNCTIONS(line)
#endif

#ifdef MORE
/* --- A source of current, for which there are no derivatives. By `kind`, a
 * current or a charge begins to flow after a time, or a current flows in a
 * transient only. */

static Node nodes_late[] = {NODE("p", "V", "A"), NODE("n", "V", "A")};
static Slope slopes_late[] = {{{0, 0}, NONE, 0}};
static Value values_late[] = {{NAME("i"), 0, "", "A", REAL, 0},
                              {NAME("after"), 0, "", "s", REAL, 0},
                              {NAME("kind"), 0, "", "", WHOLE, 0}};
enum { INSTANCES_late = 0, RESULTS_late = 0, TERMINALS_late = 2 };
static void prepare_late(void *handle, void *shared, Simulator *simulator, Answer *answer) {
    (void)handle, (void)simulator, (void)answer;
    number(&((Shared *)shared)->own, 0, 1e-3), number(&((Shared *)shared)->own, 1, 5);
}
#define start_late start_heater
static uint32_t eval_late(void *handle, void *device, void *shared, Question *question) {
    (void)handle;
    Device *own = device;
    Values *p = &((Shared *)shared)->own;
    double since = question->time - p->number[1], i = 0, q = 0;
    if (p->whole == 0 && since > 0) i = p->number[0];
    if (p->whole == 1 && question->flags & FOR_TRANSIENT) i = p->number[0];
    if (p->whole == 2 && since > 0) q = p->number[0] * since;
    own->flow[0] = i, own->flow[1] = -i, own->charge[0] = q, own->charge[1] = -q;
    return 0;
}
FUNCTIONS(late)
#endif

PUBLIC uint32_t OSDI_VERSION_MAJOR = MAJOR;
PUBLIC uint32_t OSDI_VERSION_MINOR = MINOR;
#if FLAW == 7
PUBLIC uint32_t OSDI_DESCRIPTOR_SIZE = 200;
#elif FLAW != 8
PUBLIC uint32_t OSDI_DESCRIPTOR_SIZE = sizeof(Descriptor);
#endif
PUBLIC Descriptor OSDI_DESCRIPTORS[] = {
    {.old = {COMMON(diode),
             .collapsible_count = 1,
#if FLAW == 5
             .collapsible = pairs_of_nothing,
#else
             .collapsible = collapsible_diode,
#endif
             .noise = noise_diode,
             .noise_count = 3,
             .load_noise = load_noise_diode,
             .state_count = 1,
             .step_bound = NONE,
#if FLAW == 9
             .instance_size = 64,
#elif FLAW == 10
             .evaluate = NULL,
#elif FLAW == 11
             .terminal_count = 9,
#elif FLAW == 12
             .nodes = (Node *)((char *)nodes_diode + 1),
#elif FLAW == 13
             .node_count = 1u << 30,
#elif FLAW == 14
             .slope_pointers = AT(resistive) + 4,
#elif FLAW == 15
             .name = "transistor",
#elif FLAW == 16
             .instance_parameter_count = 3,
#endif
            },
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device,
#if FLAW == 17 && MINOR >= 5
     .flags = 6,
#endif
     .noise_kinds = kinds_diode},
    {.old = {COMMON(transistor), .step_bound = NONE},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device},
    {.old = {COMMON(heater), .step_bound = NONE},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device},
    {.old = {COMMON(coil), .step_bound = NONE},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device},
    {.old = {COMMON(talker), .step_bound = AT(step)},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device,
#if MINOR >= 5
     .flags = 1,
#endif
    },
#if MINOR >= 5
    {.old = {COMMON(line), .step_bound = NONE},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device,
     .delay_count = 1,
     .delays = delays_line},
#endif
#ifdef MORE
    {.old = {COMMON(late), .step_bound = NONE},
     .is_given_in_model = given_shared,
     .is_given_in_instance = given_device,
#if MINOR >= 5
     .flags = 1,
#endif
    },
#endif
};
#if FLAW == 18
PUBLIC uint32_t OSDI_NUM_DESCRIPTORS = 0;
#else
PUBLIC uint32_t OSDI_NUM_DESCRIPTORS = COUNT(OSDI_DESCRIPTORS);
#endif
