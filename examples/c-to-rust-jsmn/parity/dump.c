/* Parity probe: feeds a file to jsmn in three modes and prints everything
 * observable (return codes, parser state, every token field). The same file is
 * built against the C header and against the Rust library (-DJSMN_HEADER). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "../jsmn.h"

static void dump(const char *tag, jsmn_parser *p, int r, jsmntok_t *t, int n) {
  printf("%s r=%d pos=%u next=%u super=%d\n", tag, r, p->pos, p->toknext, p->toksuper);
  for (int i = 0; i < n && i < (int)p->toknext; i++) {
#ifdef JSMN_PARENT_LINKS
    printf("  %d: t=%d %d..%d size=%d parent=%d\n", i, t[i].type, t[i].start, t[i].end, t[i].size, t[i].parent);
#else
    printf("  %d: t=%d %d..%d size=%d\n", i, t[i].type, t[i].start, t[i].end, t[i].size);
#endif
  }
}

int main(int argc, char **argv) {
  if (argc < 2) return 2;
  FILE *f = fopen(argv[1], "rb");
  if (!f) return 2;
  static char buf[1 << 16];
  size_t len = fread(buf, 1, sizeof buf, f);
  fclose(f);

  static jsmntok_t tok[512];
  jsmn_parser p;

  jsmn_init(&p);
  dump("count", &p, jsmn_parse(&p, buf, len, NULL, 0), NULL, 0);

  memset(tok, 0, sizeof tok);
  jsmn_init(&p);
  int r = jsmn_parse(&p, buf, len, tok, 512);
  dump("full ", &p, r, tok, 512);

  memset(tok, 0, sizeof tok);
  jsmn_init(&p);
  r = jsmn_parse(&p, buf, len, tok, 3);
  dump("small", &p, r, tok, 3);

  /* incremental: feed the first half, then the whole input, same parser */
  memset(tok, 0, sizeof tok);
  jsmn_init(&p);
  r = jsmn_parse(&p, buf, len / 2, tok, 512);
  dump("half ", &p, r, tok, 512);
  r = jsmn_parse(&p, buf, len, tok, 512);
  dump("rest ", &p, r, tok, 512);
  return 0;
}
