/* A hardbool switch is a boolean one to GCC. */
typedef unsigned char __attribute__((hardbool(2, 5))) B;
void g(B x) { switch (x) { case 0: case 1: default:; } }
void h(B x) { switch (x) { case 1:; } }
