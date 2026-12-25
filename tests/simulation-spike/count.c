/* Counts a program's calls to the platform's math library, by function and caller, from
   LD_PRELOAD: a line of JSON for each process that made any, added to $MATH_CALLS. */
#define _GNU_SOURCE
#include <complex.h>
#include <dlfcn.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
static struct { const char *name; void *from; long times; } seen[4096];
static int used;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static void count(const char *name, void *from) {
  pthread_mutex_lock(&lock);
  int i = 0;
  while (i < used && (seen[i].name != name || seen[i].from != from)) i++;
  if (i == used && used < 4096) { seen[i].name = name; seen[i].from = from; used++; }
  if (i < 4096) seen[i].times++;
  pthread_mutex_unlock(&lock);
}
#define ONE(T, F) T F(T x) { static T (*real)(T); if (!real) real = (T (*)(T))dlsym(RTLD_NEXT, #F); count(#F, __builtin_return_address(0)); return real(x); }
#define TWO(T, F) T F(T x, T y) { static T (*real)(T, T); if (!real) real = (T (*)(T, T))dlsym(RTLD_NEXT, #F); count(#F, __builtin_return_address(0)); return real(x, y); }
#define BOTH(M, F) M(double, F) M(float, F##f)
BOTH(ONE, sin) BOTH(ONE, cos) BOTH(ONE, tan) BOTH(ONE, asin) BOTH(ONE, acos) BOTH(ONE, atan)
BOTH(ONE, sinh) BOTH(ONE, cosh) BOTH(ONE, tanh) BOTH(ONE, asinh) BOTH(ONE, acosh) BOTH(ONE, atanh)
BOTH(ONE, exp) BOTH(ONE, exp2) BOTH(ONE, exp10) BOTH(ONE, expm1) BOTH(ONE, log) BOTH(ONE, log2)
BOTH(ONE, log10) BOTH(ONE, log1p) BOTH(ONE, cbrt) BOTH(ONE, erf) BOTH(ONE, erfc) BOTH(ONE, tgamma)
BOTH(ONE, lgamma) BOTH(TWO, atan2) BOTH(TWO, pow) BOTH(TWO, hypot) BOTH(TWO, fmod)
void sincos(double x, double *s, double *c) {
  static void (*real)(double, double *, double *);
  if (!real) real = (void (*)(double, double *, double *))dlsym(RTLD_NEXT, "sincos");
  count("sincos", __builtin_return_address(0));
  real(x, s, c);
}
#define COMPLEX(T, F) T F(double complex z) { static T (*real)(double complex); if (!real) real = (T (*)(double complex))dlsym(RTLD_NEXT, #F); count(#F, __builtin_return_address(0)); return real(z); }
COMPLEX(double, cabs) COMPLEX(double, carg) COMPLEX(double complex, csqrt) COMPLEX(double complex, cexp)
__attribute__((destructor)) static void tell(void) {
  const char *to = getenv("MATH_CALLS");
  FILE *f = to ? fopen(to, "a") : 0;
  if (!f) return;
  fprintf(f, "{");
  for (int i = 0; i < used; i++) {
    Dl_info at;
    unsigned long off = dladdr(seen[i].from, &at) ? (char *)seen[i].from - (char *)at.dli_fbase : 0;
    fprintf(f, "%s\"%s 0x%lx\": %ld", i ? ", " : "", seen[i].name, off, seen[i].times);
  }
  fprintf(f, "}\n");
  fclose(f);
}
