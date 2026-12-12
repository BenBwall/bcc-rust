/* Clang has no hardbool attribute: its identity ignores it as unknown. */
typedef unsigned char __attribute__ ((hardbool (0x5a))) hb;
typedef int [[gnu::hardbool]] hi;
hb b = 1;
