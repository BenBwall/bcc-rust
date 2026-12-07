void g(int);
int f(int x) {
  switch (x) {
  case 1:
    g(1);
    /* FALLTHRU */
  case 2:
    g(1);
    /* fall through */
  case 3:
    g(1);
    // fallthrough
  case 4:
    g(1);
    /* Falls Through. */
  case 5:
    g(1);
    /* -fallthrough */
  case 6:
    g(1);
    /* @fallthrough@ */
  case 7:
    g(1);
    /*FALLTHRU*/
  case 8:
    g(1);
    /* lint -fallthrough */
  case 9:
    g(1);
    /* else fallthrough */
  case 10:
    g(1);
    /* intentional fallthrough */
  case 11:
    g(1);
    /* FALLTHRU */
    /* another comment */
  case 12:
    g(1);
    /* FALLTHRU */ g(2);
  case 13:
    g(1); /* FALLTHRU */
  case 14:
    g(1);
    /* fall thru */
  case 15:
    g(1);
    /* fall-through */
  case 16:
    g(1);
    /* fallthrough... yes */
  case 17:
    g(1);
    /* this falls through to the next */
  case 18:
    g(1);
    /* FALLS THROUGH */
  case 19:
    g(1);
    /* Fallthrough! */
  case 20:
    { g(1); /* FALLTHRU */ }
  case 21:
    { g(1); } /* FALLTHRU */
  case 22:
    if (x) { g(1); /* fallthrough */ } else { g(2); }
  case 23:
    g(1);
    /* FALLTHRU */
#define X 1
  case 24:
    g(1);
    /* FALLTHRU */
  lab:
  case 25:
    g(1);
    //FALLTHRU
  default:
    g(3);
  }
  goto lab;
  return 0;
}
