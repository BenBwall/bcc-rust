#pragma GCC system_header
__attribute__((deprecated)) int sys_old(void);
[[nodiscard]] int sys_checked(void);
static inline int sys_wrapper(void) { sys_checked(); return sys_old(); }
#define SYS_OLD() sys_old()
#define SYS_CHECKED() sys_checked()
