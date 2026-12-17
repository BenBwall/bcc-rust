/* A nested definition in a statement expression of a parameter's
   declaration (GCC's noncompile/pr30552-4.c): GCC accepts it; bcc refuses it,
   and Clang rejects every nested definition. */
int main(void)
{
  void fun(int a[({ void h(void) {} 10; })]) {}
  return 0;
}
