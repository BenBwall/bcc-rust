/* A warning that -Werror, -Werror= or a pragma makes an error does not stop
   Clang's -Wreturn-type, as an error by default does. */
int converted(void) {
    int x = 1.5;
    return x;
}
int some(int x) {
    if (x)
        return 1;
}
#pragma clang diagnostic error "-Wc23-extensions"
int labelled(void) {
end:
}
int none(void) {
}
