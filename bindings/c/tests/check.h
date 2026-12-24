/* A small set of tools for the tests. */
#ifndef CHECK_H
#define CHECK_H

#include <math.h>
#include <stdio.h>
#include <string.h>

#include "rustscape.h"

static int failures = 0;

#define CHECK(condition)                                                \
  do {                                                                  \
    if (!(condition)) {                                                 \
      ++failures;                                                       \
      printf("%s:%d: not true: %s\n", __FILE__, __LINE__, #condition);  \
    }                                                                   \
  } while (0)

/* The call must succeed. */
#define OK(call)                                                        \
  do {                                                                  \
    if ((call) != RUSTSCAPE_STATUS_OK) {                                \
      ++failures;                                                       \
      printf("%s:%d: %s failed:\n%s\n", __FILE__, __LINE__, #call,      \
             rustscape_last_error_text());                              \
    }                                                                   \
  } while (0)

/* The call must fail with a status and a text in its message. */
#define FAILS(call, expected, part)                                     \
  do {                                                                  \
    rustscape_status found = (call);                                    \
    if (found != (expected) ||                                          \
        strstr(rustscape_last_error_text(), (part)) == NULL) {          \
      ++failures;                                                       \
      printf("%s:%d: %s gave %d and:\n%s\n", __FILE__, __LINE__, #call, \
             (int)found, rustscape_last_error_text());                  \
    }                                                                   \
  } while (0)

#define REFUSED(call, part) FAILS(call, RUSTSCAPE_STATUS_INVALID_ARGUMENT, part)
#define WRONG_MODEL(call, part) FAILS(call, RUSTSCAPE_STATUS_ERROR, part)

#define CLOSE(found, expected, tolerance)                                      \
  do {                                                                         \
    double left = (found), right = (expected);                                 \
    if (!(fabs(left - right) <= (tolerance))) {                                \
      ++failures;                                                              \
      printf("%s:%d: %s is %.17g instead of %.17g\n", __FILE__, __LINE__,      \
             #found, left, right);                                             \
    }                                                                          \
  } while (0)

static int finish(void) {
  size_t left = 1;
  OK(rustscape_object_count(&left));
  if (left != 0) {
    ++failures;
    printf("%lu objects were not released\n", (unsigned long)left);
  }
  printf("%d failures\n", failures);
  return failures == 0 ? 0 : 1;
}

#endif
