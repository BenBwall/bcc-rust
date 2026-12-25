/* Clang looks for the member a counted_by names among the record's earlier
   members, through anonymous structures in both directions: into an earlier
   anonymous member and out to the record an anonymous structure is a member
   of (the Linux struct_group pattern). */
struct a1 { int n; struct { int m; int *p __attribute__((counted_by(n))); }; };
struct a2 { int n; struct { int m; int a[] __attribute__((counted_by(n))); }; };
struct a3 { int n; struct { struct { int *p __attribute__((counted_by(n))); }; }; };
struct a4 { struct { int n; }; struct { int *p __attribute__((counted_by(n))); }; };
struct a5 { struct { int n; }; int *p __attribute__((counted_by(n))); };
/* A later member, or none at all, is no count. */
struct b1 { struct { int *p __attribute__((counted_by(n))); }; int n; };
struct b2 { int n; struct { int *p __attribute__((counted_by(m))); }; };
