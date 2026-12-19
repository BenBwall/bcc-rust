// #import reads a header once; GCC deprecates it and the assertions.
#import "pp-import-once.h"
#import "pp-import-once.h"
#include "pp-import-once.h"
#assert machine(x86)
#unassert machine
struct imported value;
