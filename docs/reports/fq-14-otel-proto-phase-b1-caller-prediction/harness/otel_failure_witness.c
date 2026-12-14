/*
 * Allocation-failure witness for FQ-14 (OTEL-PROTO-PHASE-B1-CALLER-PREDICTION).
 *
 * OTEL-PROTO-PHASE-B1's landing reports `set_spans` and `set_scope_spans` of
 * lib/ctraces/src/ctr_encode_opentelemetry.c provisional Unsafe: the array
 * allocated before the loop (:876 / :984) is still held when the first
 * element's initialize_span() / initialize_scope_span() fails, because the
 * cleanup is guarded by `index > 0`.
 *
 * This driver compiles the pinned translation unit itself, unmodified, by
 * including it (so its static functions are callable), and calls the two
 * functions directly on a ctraces context it builds with the pinned ctraces
 * API. Allocation failure is injected deterministically: the k-th `calloc`
 * whose immediate caller symbolizes to the target function returns NULL.
 * Every calloc/malloc/realloc/free is routed through `-Wl,--wrap` link
 * wrappers into a ledger, so the driver can say which allocation is still
 * live when the function returns. LeakSanitizer then runs a recoverable leak
 * check, whose report names the allocation stack independently of the ledger.
 *
 * Usage: otel-failure-witness SCENARIO
 *   spans_fail_first       one span, the 1st initialize_span calloc fails
 *   spans_fail_second      two spans, the 2nd initialize_span calloc fails
 *   spans_no_failure       one span, no injection (control)
 *   scope_fail_first       one scope span, the 1st initialize_scope_span fails
 *   scope_fail_second      two scope spans, the 2nd initialize_scope_span fails
 *   scope_no_failure       one scope span, no injection (control)
 *
 * Output: one line `WITNESS {json}` on stdout, then LeakSanitizer's own
 * report (if any) on stderr. Exit status is 0 when the scenario ran to the
 * leak check; the leak verdict is in the JSON, not in the exit status.
 */
#include "ctr_encode_opentelemetry.c"

#include <sanitizer/common_interface_defs.h>
#include <sanitizer/lsan_interface.h>
#include <stdio.h>
#include <string.h>

void *__real_calloc(__SIZE_TYPE__ nmemb, __SIZE_TYPE__ size);
void *__real_malloc(__SIZE_TYPE__ size);
void *__real_realloc(void *ptr, __SIZE_TYPE__ size);
void __real_free(void *ptr);

#define LEDGER_MAX 4096

/* The ledger keeps each address masked, so the ledger itself is not a
 * reference LeakSanitizer could count as keeping a block reachable. */
#define LEDGER_MASK ((__UINTPTR_TYPE__) 0xa5a5a5a5a5a5a5a5ULL)
#define LEDGER_KEY(p) (((__UINTPTR_TYPE__) (p)) ^ LEDGER_MASK)

struct ledger_entry {
    __UINTPTR_TYPE__ key;
    char caller[64];
    int live;
};

static struct ledger_entry ledger[LEDGER_MAX];
static int ledger_used;
static int recording;

static const char *inject_caller;
static int inject_ordinal;
static int inject_seen;
static int injected;
static char injected_caller[64];

static void caller_name(void *pc, char *out, unsigned len)
{
    out[0] = '\0';
    /* the return address points after the call: step back into it */
    __sanitizer_symbolize_pc((char *) pc - 1, "%f", out, len);
}

static void ledger_add(void *ptr, const char *caller)
{
    if (!recording || ptr == NULL || ledger_used >= LEDGER_MAX) {
        return;
    }
    ledger[ledger_used].key = LEDGER_KEY(ptr);
    strncpy(ledger[ledger_used].caller, caller, sizeof(ledger[0].caller) - 1);
    ledger[ledger_used].live = 1;
    ledger_used++;
}

static void ledger_release(void *ptr)
{
    int i;

    if (ptr == NULL) {
        return;
    }
    for (i = ledger_used - 1; i >= 0; i--) {
        if (ledger[i].live && ledger[i].key == LEDGER_KEY(ptr)) {
            ledger[i].live = 0;
            return;
        }
    }
}

void *__wrap_calloc(__SIZE_TYPE__ nmemb, __SIZE_TYPE__ size)
{
    char caller[64];
    void *ptr;

    caller[0] = '\0';
    if (recording) {
        caller_name(__builtin_return_address(0), caller, sizeof(caller));
        if (inject_caller != NULL && strcmp(caller, inject_caller) == 0) {
            inject_seen++;
            if (inject_seen == inject_ordinal) {
                injected = 1;
                strncpy(injected_caller, caller, sizeof(injected_caller) - 1);
                return NULL;
            }
        }
    }
    ptr = __real_calloc(nmemb, size);
    ledger_add(ptr, caller);
    return ptr;
}

void *__wrap_malloc(__SIZE_TYPE__ size)
{
    char caller[64];
    void *ptr;

    caller[0] = '\0';
    if (recording) {
        caller_name(__builtin_return_address(0), caller, sizeof(caller));
    }
    ptr = __real_malloc(size);
    ledger_add(ptr, caller);
    return ptr;
}

void *__wrap_realloc(void *old, __SIZE_TYPE__ size)
{
    char caller[64];
    void *ptr;

    caller[0] = '\0';
    if (recording) {
        caller_name(__builtin_return_address(0), caller, sizeof(caller));
    }
    ptr = __real_realloc(old, size);
    if (ptr != NULL) {
        ledger_release(old);
        ledger_add(ptr, caller);
    }
    return ptr;
}

void __wrap_free(void *ptr)
{
    ledger_release(ptr);
    __real_free(ptr);
}

static int live_from(const char *caller)
{
    int i;
    int count = 0;

    for (i = 0; i < ledger_used; i++) {
        if (ledger[i].live && strcmp(ledger[i].caller, caller) == 0) {
            count++;
        }
    }
    return count;
}

static int acquired_from(const char *caller)
{
    int i;
    int count = 0;

    for (i = 0; i < ledger_used; i++) {
        if (strcmp(ledger[i].caller, caller) == 0) {
            count++;
        }
    }
    return count;
}

static void add_span(struct ctrace *ctx, struct ctrace_scope_span *scope_span)
{
    struct ctrace_span *span;

    span = ctr_span_create(ctx, scope_span, "qcore-witness-span", NULL);
    if (span == NULL) {
        fprintf(stderr, "ctr_span_create failed\n");
        exit(2);
    }
}

int main(int argc, char **argv)
{
    const char *scenario;
    const char *loop;
    const char *array_caller;
    const char *element_caller;
    struct ctrace_opts opts;
    struct ctrace *ctx;
    struct ctrace_resource_span *resource_span;
    struct ctrace_scope_span *scope_span;
    struct ctrace_scope_span *second_scope_span;
    int elements;
    int fail_ordinal;
    int result_null;
    int array_live;
    int elements_live;
    int array_acquired;
    int elements_acquired;
    int leaks;
    void *result;

    if (argc != 2) {
        fprintf(stderr, "usage: %s SCENARIO\n", argv[0]);
        return 2;
    }
    scenario = argv[1];

    if (strcmp(scenario, "spans_fail_first") == 0) {
        loop = "spans"; elements = 1; fail_ordinal = 1;
    }
    else if (strcmp(scenario, "spans_fail_second") == 0) {
        loop = "spans"; elements = 2; fail_ordinal = 2;
    }
    else if (strcmp(scenario, "spans_no_failure") == 0) {
        loop = "spans"; elements = 1; fail_ordinal = 0;
    }
    else if (strcmp(scenario, "scope_fail_first") == 0) {
        loop = "scope_spans"; elements = 1; fail_ordinal = 1;
    }
    else if (strcmp(scenario, "scope_fail_second") == 0) {
        loop = "scope_spans"; elements = 2; fail_ordinal = 2;
    }
    else if (strcmp(scenario, "scope_no_failure") == 0) {
        loop = "scope_spans"; elements = 1; fail_ordinal = 0;
    }
    else {
        fprintf(stderr, "unknown scenario %s\n", scenario);
        return 2;
    }

    ctr_opts_init(&opts);
    ctx = ctr_create(&opts);
    resource_span = ctr_resource_span_create(ctx);
    scope_span = ctr_scope_span_create(resource_span);
    if (ctx == NULL || resource_span == NULL || scope_span == NULL) {
        fprintf(stderr, "ctraces setup failed\n");
        return 2;
    }
    add_span(ctx, scope_span);
    if (strcmp(loop, "spans") == 0) {
        if (elements == 2) {
            add_span(ctx, scope_span);
        }
        array_caller = "initialize_spans";
        element_caller = "initialize_span";
    }
    else {
        if (elements == 2) {
            second_scope_span = ctr_scope_span_create(resource_span);
            if (second_scope_span == NULL) {
                fprintf(stderr, "ctraces setup failed\n");
                return 2;
            }
            add_span(ctx, second_scope_span);
        }
        array_caller = "initialize_scope_spans";
        element_caller = "initialize_scope_span";
    }

    inject_caller = fail_ordinal > 0 ? element_caller : NULL;
    inject_ordinal = fail_ordinal;

    recording = 1;
    if (strcmp(loop, "spans") == 0) {
        result = set_spans(scope_span);
    }
    else {
        result = set_scope_spans(resource_span);
    }
    recording = 0;

    result_null = result == NULL;
    array_acquired = acquired_from(array_caller);
    elements_acquired = acquired_from(element_caller);
    array_live = live_from(array_caller);
    elements_live = live_from(element_caller);

    /* a successful call hands custody to the caller: release it as the
     * encoder's own destroy path does, so the control ends clean */
    if (result != NULL) {
        if (strcmp(loop, "spans") == 0) {
            destroy_spans(result, elements);
        }
        else {
            destroy_scope_spans(result, elements);
        }
    }

    printf("WITNESS {\"scenario\":\"%s\",\"loop\":\"%s\",\"elements\":%d,"
           "\"fail_ordinal\":%d,\"injected\":%s,\"injected_caller\":\"%s\","
           "\"result_null\":%s,\"array_caller\":\"%s\",\"array_acquired\":%d,"
           "\"array_live_at_return\":%d,\"element_caller\":\"%s\","
           "\"elements_acquired\":%d,\"elements_live_at_return\":%d}\n",
           scenario, loop, elements, fail_ordinal, injected ? "true" : "false",
           injected_caller, result_null ? "true" : "false", array_caller,
           array_acquired, array_live, element_caller, elements_acquired,
           elements_live);
    fflush(stdout);

    leaks = __lsan_do_recoverable_leak_check();
    printf("LSAN {\"leaks_reported\":%s}\n", leaks ? "true" : "false");
    fflush(stdout);

    ctr_destroy(ctx);
    return 0;
}
