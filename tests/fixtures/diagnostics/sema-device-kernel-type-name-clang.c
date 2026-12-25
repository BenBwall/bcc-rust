/* Clang takes device_kernel for a declaration's attribute: in a type name,
   which declares nothing, it warns that it ignored it and the type stays
   plain, so the cast's call is an ordinary one. */
extern void *get(void);
extern int h(int);
int cast(void) { return ((int (__attribute__((device_kernel)) *)(int))get())(1); }
int size(void) { return sizeof(__attribute__((device_kernel)) int (*)(int)); }
int typeof_name(void) { typeof(int (__attribute__((device_kernel)) *)(int)) p = get(); return p(1); }
/* A declaration takes it as a calling convention Clang does not support. */
__attribute__((device_kernel)) int kernel(int);
/* No declaration's attribute in a standard spelling. */
int scoped(void) { return sizeof(int (* [[clang::device_kernel]])(int)); }
