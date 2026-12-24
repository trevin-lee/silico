/* Temporary (docs/study/simulation-mesher.md's spike): the C library's rand and srand in
 * Gmsh's place, one sequence on every platform (POSIX's example generator, on 64 bits).
 * SPIKE_RAND=libc hands calls on to the platform's, to show what its rand alone changes. */
#include <stdint.h>
#include <stdlib.h>

static uint64_t state = 1;
static int platform_rand = -1;

static int use_platform(void) {
  if (platform_rand < 0) {
    const char *v = getenv("SPIKE_RAND");
    platform_rand = v && v[0] == 'l';
  }
  return platform_rand;
}
void silico_srand(unsigned seed) {
  if (use_platform()) srand(seed);
  else state = seed;
}
int silico_rand(void) {
  if (use_platform()) return rand();
  state = state * UINT64_C(6364136223846793005) + UINT64_C(1442695040888963407);
  return (int)((state >> 33) & 0x7fffffff);
}
