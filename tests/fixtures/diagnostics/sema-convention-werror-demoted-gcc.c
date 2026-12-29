/* GCC's `-Werror -Wno-error=attributes` leaves the convention warnings
   warnings, before a later `ignored` pragma and without one. */
int __attribute__((ms_abi)) value;
void __attribute__((stdcall)) g(void);
#pragma GCC diagnostic ignored "-Wattributes"
