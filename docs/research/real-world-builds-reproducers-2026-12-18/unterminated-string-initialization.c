/* nginx 1.26.2's src/http/v2/ngx_http_v2_filter_module.c, reduced. Clang 23
   warns under -Wextra (-Wunterminated-string-initialization), which nginx's
   configure turns into an error with -Werror for Clang, so the reference
   build stops where bcc's, which did not warn, went on. The campaign builds
   nginx with --with-cc-opt=-Wno-error in every arm. bcc now warns as
   Clang does (L2).

   clang -Wextra -c unterminated-string-initialization.c   (warning)
   bcc --clang-mode -Wextra -c unterminated-string-initialization.c   (warning) */
static const unsigned char nginx[5] = "\x84\xaa\x63\x55\xe7";

const unsigned char *name(void) { return nginx; }
