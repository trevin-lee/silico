/* srand and rand in Gmsh, in place of the C library's (build.sh names them so): each platform's own
 * gives another sequence, and Gmsh shifts points and orders tetrahedra by it, so with those no body
 * is meshed alike on Linux and macOS (docs/study/simulation-mesher.md, section 3). A linear
 * congruential generator on 64 bits, its top 31 given: RAND_MAX is 2^31 - 1 on both. */
#include <stdint.h>

static uint64_t state = 1;

void silico_srand(unsigned seed) { state = seed; }

int silico_rand(void) {
  state = state * UINT64_C(6364136223846793005) + UINT64_C(1442695040888963407);
  return (int)(state >> 33);
}
