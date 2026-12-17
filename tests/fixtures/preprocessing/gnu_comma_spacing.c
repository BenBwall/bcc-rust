#define STR(x) #x
#define XS(x) STR(x)
#define E(fmt, ...) f(fmt , ## __VA_ARGS__)
#define S(fmt, ...) f(fmt, ##__VA_ARGS__)
#define N(fmt, args...) f(fmt , ## args)
#define O(fmt, ...) f(fmt __VA_OPT__(,) __VA_ARGS__)
#define B(...) [ , ## __VA_ARGS__ x]
#define M(x, ...) <x , ## __VA_ARGS__ y>
#define T(x, ...) x , ## __VA_ARGS__
#define K2(...) start , ## __VA_ARGS__
#define P(x, ...) x##,##__VA_ARGS__
#define Q(x, ...) x ## , ## __VA_ARGS__ tail
#define CALL(m) m
E(a,) E(a, 1) E(a, 1, 2)
S(a) S(a,) S(a, 1)
N(a,) N(a, 1)
O(a) O(a,) O(a, 1)
B() B(1) M(p) M(p, q)
(T(1)) [T(1)] {T(1)} T(1)"s" T(1)T(2) T(1)
(K2()) [K2(1)] K2()
P(1) [P(1)] (P(1)) P(1)"s" P(1)P(2)
Q(1) [Q(1)]
CALL(T(1)) CALL([T(1)]) CALL(P(1)) CALL(S(a))
XS(E(a,)) XS([T(1)]) XS(T(1)T(2)) XS(f(T(a))) XS((K2())) XS(P(1)) XS([P(1)]) XS(B()) XS(M(p)) XS(O(a)) XS(Q(1)) XS(S(a))
