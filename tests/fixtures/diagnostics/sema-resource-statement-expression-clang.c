// A statement expression that a macro of bcc's own headers writes stands
// where the reference's header has a builtin, and is taken at file scope;
// the user's own, in the same positions, is refused.
#include <immintrin.h>
extern __m512i z;
int size = sizeof(_mm512_shuffle_epi32(z, 1));
__typeof__(_mm512_shuffle_epi32(z, 1)) typed;
_Static_assert(sizeof(_mm512_shuffle_epi32(z, 1)) == 64, "a 512-bit vector");
int own_size = sizeof(({ 1; }));
__typeof__(({ 1; })) own_typed;
_Static_assert(sizeof(({ 1; })) == 4, "an int");
