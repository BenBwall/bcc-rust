/* GCC's closest-subobject answers of __builtin_object_size modes 1 and 3
   (and of __builtin_dynamic_object_size): through pointers held in
   variables, bounded by the complete object when it is known, with
   trailing arrays flexible as -fstrict-flex-arrays and strict_flex_array
   say. Without optimization GCC answers only an address the operand forms
   itself, with no pointer arithmetic in modes 1 and 3, and nothing it
   reaches through a pointer. GCC 14 at -O0 and -O2 gives these answers,
   except as noted. Prints "ok". */
typedef __SIZE_TYPE__ size_t;
extern void *malloc (size_t);
extern void free (void *);
extern int printf (const char *, ...);

#define UNKNOWN ((size_t) -1)
static int failures;
#define CHECK(expr, expected)                                             \
  do {                                                                    \
    size_t got_ = (expr), want_ = (expected);                             \
    if (got_ != want_) {                                                  \
      printf ("line %d: %s = %zu, expected %zu\n", __LINE__, #expr, got_, \
              want_);                                                     \
      failures++;                                                         \
    }                                                                     \
  } while (0)
#ifdef __OPTIMIZE__
#define OPT(optimized, unoptimized) (optimized)
#else
#define OPT(optimized, unoptimized) (unoptimized)
#endif

struct rec { char name[10]; int tag; char tail[10]; };      /* 28 bytes */
struct hdr { int n; char data[8]; };                         /* trailing [8] */
struct strict { int n; char data[8] __attribute__ ((strict_flex_array (3))); };
struct one { int n; char data[1] __attribute__ ((strict_flex_array (1))); };
union alt { int word; char bytes[3]; };
struct flex { int n; char data[]; };
struct outer { int m; struct flex inner; };
struct fixed { int m; struct hdr inner; };
struct pair { struct rec r[4]; };

char tentative[];
static struct rec none[0];

__attribute__ ((noinline)) static size_t
member_of (struct pair *p, int i)
{
  return __builtin_object_size (&p->r[i].name[2], 1);
}

__attribute__ ((noinline)) static void
through_parameters (struct hdr *h, struct strict *s, struct one *o, union alt *u,
                    struct outer *out, struct fixed *fix)
{
  /* A trailing array reached through a pointer may run past its bound
     (level 0, the default), unless its own level says otherwise. */
  CHECK (__builtin_object_size (h->data, 1), UNKNOWN);
  CHECK (__builtin_object_size (h->data, 3), 0);
  CHECK (__builtin_object_size (s->data, 1), OPT (8, UNKNOWN));
  CHECK (__builtin_object_size (s->data, 3), OPT (8, 0));
  CHECK (__builtin_object_size (o->data, 1), UNKNOWN);
  CHECK (__builtin_object_size (&h->n, 1), OPT (4, UNKNOWN));
  /* Any member of a union ends it. */
  CHECK (__builtin_object_size (u->bytes, 1), UNKNOWN);
  CHECK (__builtin_object_size (&u->word, 1), OPT (4, UNKNOWN));
  /* A structure that ends in a C99 flexible array member is flexible as a
     member; one that ends in [8] is not. */
  CHECK (__builtin_object_size (&out->inner, 1), UNKNOWN);
  CHECK (__builtin_object_size (&fix->inner, 1), OPT (sizeof fix->inner, UNKNOWN));
}

int
main (void)
{
  struct rec r;
  char *p = &r.name[3];
  /* The member a pointer variable holds bounds it, once optimized. */
  CHECK (__builtin_object_size (p, 0), OPT (sizeof r - 3, UNKNOWN));
  CHECK (__builtin_object_size (p, 1), OPT (7, UNKNOWN));
  CHECK (__builtin_object_size (p, 3), OPT (7, 0));
  CHECK (__builtin_dynamic_object_size (p, 1), OPT (7, UNKNOWN));
  p += 2;
  CHECK (__builtin_object_size (p, 1), OPT (5, UNKNOWN));
  /* The operand's own address is answered at every level; arithmetic on
     it in modes 1 and 3 only when optimizing. GCC 14 answers mode 3 of
     `r.tail + 4` with the rest of `r` (8), more than `r.tail` holds. */
  CHECK (__builtin_object_size (&r.name[3], 1), 7);
  CHECK (__builtin_object_size (r.tail + 4, 1), OPT (6, UNKNOWN));
  CHECK (__builtin_object_size (r.tail + 4, 3), OPT (6, 0));
  CHECK (__builtin_object_size (&r.tag, 3), 4);

  /* A smaller allocation than the type bounds every member: mode 3 never
     answers more than the object holds. */
  struct rec *small = malloc (__builtin_offsetof (struct rec, tail) + 6);
  CHECK (__builtin_object_size (small->tail, 1), OPT (6, UNKNOWN));
  CHECK (__builtin_object_size (small->tail, 3), OPT (6, 0));
  CHECK (__builtin_object_size (small->name, 3), OPT (10, 0));
  CHECK (__builtin_object_size (small->name, 0), OPT (22, UNKNOWN));
  free (small);

  /* An element of an array of structures, at a run-time index. */
  struct pair pr;
  CHECK (member_of (&pr, 2), OPT (8, UNKNOWN));

  /* A tentative array is completed with one element; a declared array of
     no elements holds nothing. */
  CHECK (__builtin_object_size (tentative, 1), 1);
  CHECK (__builtin_object_size (none[0].name, 1), 0);
  CHECK (__builtin_object_size (&none[0].tag, 3), 0);

  struct hdr h;
  struct strict s;
  struct one o;
  union alt u;
  struct outer out;
  struct fixed fix;
  through_parameters (&h, &s, &o, &u, &out, &fix);
  if (failures)
    return 1;
  printf ("ok\n");
  return 0;
}
