/* Notes each call a program makes to the platform's inexact math, by function and by where it's
   called from, when it's loaded ahead of libm (LD_PRELOAD). When the program ends, a line for each
   goes to the file $MATH_CALLS names: the function, the call's place in the program, how often.
   math_calls.py builds it, and reads that. Linux's alone. */
#define _GNU_SOURCE
#include <complex.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>

enum { MOST = 4096 };
static struct { const char *name; void *from; long times; } seen[MOST];
static int used;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;

static void note(const char *name, void *from) {
  pthread_mutex_lock(&lock);
  int i = 0;
  while (i < used && (seen[i].name != name || seen[i].from != from)) i++;
  if (i == used) {
    if (used == MOST) { fprintf(stderr, "math_calls: more than %d places\n", MOST); abort(); }
    seen[i].name = name, seen[i].from = from, used++;
  }
  seen[i].times++;
  pthread_mutex_unlock(&lock);
}

/* A function in libm's place, which notes the call and hands it on. */
#define PASS(RESULT, NAME, TAKES, GIVES) \
  RESULT NAME TAKES { \
    static RESULT (*real) TAKES; \
    if (!real) real = (RESULT (*) TAKES)dlsym(RTLD_NEXT, #NAME); \
    note(#NAME, __builtin_return_address(0)); \
    return real GIVES; \
  }
#define ONE(NAME) PASS(double, NAME, (double x), (x)) PASS(float, NAME##f, (float x), (x))
#define TWO(NAME) PASS(double, NAME, (double x, double y), (x, y)) PASS(float, NAME##f, (float x, float y), (x, y))
ONE(sin) ONE(cos) ONE(tan) ONE(asin) ONE(acos) ONE(atan) ONE(sinh) ONE(cosh) ONE(tanh)
ONE(asinh) ONE(acosh) ONE(atanh) ONE(exp) ONE(exp2) ONE(exp10) ONE(expm1) ONE(log) ONE(log2)
ONE(log10) ONE(log1p) ONE(cbrt) ONE(erf) ONE(erfc) ONE(tgamma) ONE(lgamma)
TWO(atan2) TWO(pow) TWO(hypot)
PASS(double, cabs, (double complex z), (z))
PASS(double, carg, (double complex z), (z))
PASS(double complex, csqrt, (double complex z), (z))
PASS(double complex, cexp, (double complex z), (z))
PASS(double complex, clog, (double complex z), (z))
PASS(double complex, cpow, (double complex z, double complex w), (z, w))
void sincos(double x, double *s, double *c) {
  static void (*real)(double, double *, double *);
  if (!real) real = (void (*)(double, double *, double *))dlsym(RTLD_NEXT, "sincos");
  note("sincos", __builtin_return_address(0));
  real(x, s, c);
}

__attribute__((destructor)) static void tell(void) {
  const char *to = getenv("MATH_CALLS");
  FILE *f = to ? fopen(to, "a") : NULL;
  if (!f) return;
  for (int i = 0; i < used; i++) {
    Dl_info at;
    unsigned long place = dladdr(seen[i].from, &at) ? (char *)seen[i].from - (char *)at.dli_fbase : 0;
    fprintf(f, "%s 0x%lx %ld\n", seen[i].name, place, seen[i].times);
  }
  fclose(f);
}
