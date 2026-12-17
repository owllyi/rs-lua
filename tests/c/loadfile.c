#define _POSIX_C_SOURCE 200809L
#include "lauxlib.h"
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define BOM "\xef\xbb\xbf"
#define SRC "return 42, 'a\\0b'"
static char path[] = "target/loadfile-XXXXXX";
typedef struct { unsigned char bytes[1024]; size_t n; } Dump;

static int writer(lua_State *L, const void *p, size_t n, void *ud) {
  Dump *d = ud;
  (void)L;
  assert(d->n + n <= sizeof d->bytes);
  if (n) memcpy(d->bytes + d->n, p, n);
  d->n += n;
  return 0;
}

static void save(const void *p, size_t n, const Dump *chunk) {
  FILE *f = fopen(path, "wb");
  assert(f && fwrite(p, 1, n, f) == n);
  if (chunk) assert(fwrite(chunk->bytes, 1, chunk->n, f) == chunk->n);
  assert(!fclose(f));
}

static void boundary(lua_State *L) {
  assert(lua_gettop(L) == 1 && lua_tointeger(L, 1) == 71);
}

static void failed(lua_State *L, int status, int expected, const char *message) {
  assert(status == expected && lua_gettop(L) == 2 && lua_type(L, -1) == LUA_TSTRING);
  const char *actual = lua_tostring(L, -1);
  if (strcmp(actual, message)) fprintf(stderr, "expected '%s', got '%s'\n", message, actual);
  assert(!strcmp(actual, message));
  lua_pop(L, 1);
  boundary(L);
}

static Dump compile(lua_State *L, const char *text, const char *name) {
  Dump d = {0};
  assert(luaL_loadbufferx(L, text, strlen(text), name, "t") == LUA_OK);
  assert(!lua_dump(L, writer, &d, 0) && d.n > 0);
  lua_pop(L, 1);
  boundary(L);
  return d;
}

static void loaded(lua_State *L, int status, const Dump *expected) {
  assert(status == LUA_OK && lua_gettop(L) == 2 && lua_isfunction(L, -1));
  if (expected) {
    Dump d = {0};
    assert(!lua_dump(L, writer, &d, 0));
    assert(d.n == expected->n && !memcmp(d.bytes, expected->bytes, d.n));
  }
  assert(lua_pcall(L, 0, LUA_MULTRET, 0) == LUA_OK);
  if (expected) {
    size_t n;
    const char *s = lua_tolstring(L, -1, &n);
    assert(n == 3 && s && !memcmp(s, "a\0b", 3) && lua_tointeger(L, -2) == 42);
    lua_pop(L, 2);
  }
  boundary(L);
}

int main(void) {
  int fd = mkstemp(path);
  assert(fd >= 0 && !close(fd));
  lua_State *L = luaL_newstate();
  assert(L);
  lua_pushinteger(L, 71);
  char name[128], msg[256];
  snprintf(name, sizeof name, "@%s", path);
  Dump plain = compile(L, SRC, name);
  Dump line2 = compile(L, "\n" SRC, name);
  Dump from_stdin = compile(L, "\n" SRC, "=stdin");
  const char *empty[] = { "", BOM, "#no newline", BOM "#!" };
  for (size_t i = 0; i < sizeof empty / sizeof empty[0]; ++i) {
    save(empty[i], strlen(empty[i]), NULL);
    loaded(L, luaL_loadfile(L, path), NULL);
  }
  save(BOM SRC, sizeof(BOM SRC)-1, NULL);
  loaded(L, luaL_loadfilex(L, path, "t"), &plain);
  failed(L, luaL_loadfilex(L, path, "b"), LUA_ERRSYNTAX,
         "attempt to load a text chunk (mode is 'b')");
  failed(L, luaL_loadfilex(L, path, ""), LUA_ERRSYNTAX,
         "attempt to load a text chunk (mode is '')");
  save(BOM "#!lua\r\n" SRC, sizeof(BOM "#!lua\r\n" SRC)-1, NULL);
  loaded(L, luaL_loadfile(L, path), &line2);
  assert(freopen(path, "rb", stdin));
  assert(fgetc(stdin) == 0xef && ungetc(0xef, stdin) == 0xef);
  loaded(L, luaL_loadfilex(L, NULL, "bt"), &from_stdin);
  assert(!ferror(stdin) && feof(stdin));
  loaded(L, luaL_loadfile(L, NULL), NULL);

  /* Exercise several input blocks and a first line with an embedded NUL. */
  char big[20000];
  memset(big, ' ', sizeof big);
  big[0] = '#';
  big[100] = '\0';
  memcpy(big + sizeof big - sizeof SRC, "\n" SRC, sizeof SRC);
  save(big, sizeof big, NULL);
  loaded(L, luaL_loadfilex(L, path, "tb"), &line2);
  save("#!lua\nlocal =", sizeof("#!lua\nlocal =")-1, NULL);
  snprintf(msg, sizeof msg, "%s:2: <name> expected near '='", path);
  failed(L, luaL_loadfile(L, path), LUA_ERRSYNTAX, msg);
  assert(freopen(path, "rb", stdin));
  failed(L, luaL_loadfile(L, NULL), LUA_ERRSYNTAX, "stdin:2: <name> expected near '='");

  save("", 0, &plain);
  loaded(L, luaL_loadfilex(L, path, "b"), &plain);
  failed(L, luaL_loadfilex(L, path, "t"), LUA_ERRSYNTAX,
         "attempt to load a binary chunk (mode is 't')");
  save(BOM "#binary\0file\n", sizeof(BOM "#binary\0file\n")-1, &plain);
  loaded(L, luaL_loadfile(L, path), &plain);
  assert(freopen(path, "rb", stdin));
  loaded(L, luaL_loadfilex(L, NULL, "b"), &plain);
  save("\x1bLua", 4, NULL);
  snprintf(msg, sizeof msg, "%s: bad binary format (truncated chunk)", path);
  failed(L, luaL_loadfile(L, path), LUA_ERRSYNTAX, msg);
  assert(!remove(path));
  snprintf(msg, sizeof msg, "cannot open %s: %s", path, strerror(ENOENT));
  failed(L, luaL_loadfile(L, path), LUA_ERRFILE, msg);
  failed(L, luaL_loadfile(L, "."), LUA_ERRFILE, "cannot read .");
  lua_close(L);
  puts("loadfile: preambles, chunk metadata, text/binary, stdin, modes, errors and stack OK");
}
