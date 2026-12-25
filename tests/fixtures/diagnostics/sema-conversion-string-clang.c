_Bool f(void){return "x";}
void g(void){_Bool b = "y"; (void)b;}
int h(void){ if ("z") return 1; return 0; }
enum E{A}; enum G{B}; void k(enum E e){ enum G g = e; (void)g; }
struct S{int s1:1;}; void m(struct S*p){p->s1=1;}
int n(void){ return 1e100; }
int o(double d){ int i = 0.5; return i;}
