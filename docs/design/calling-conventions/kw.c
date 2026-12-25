int __vectorcall vc(int);
int __stdcall sc(int);
int __cdecl cd(int);
int (__vectorcall *vp)(int);
struct S { int x; } s1;
void u(void) { s1 = vc; s1 = sc; s1 = cd; s1 = vp; }
