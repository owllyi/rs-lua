/* code.lua checks opcode names, operand A and instruction equality.
 * Decode actual root code from the live function as in tests/code_probe.lua.
 * Only called with functions created by the pinned all.lua suite. */
#include "lauxlib.h"
#include "lopnames.h"
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static size_t number(const unsigned char *bytes, size_t size, size_t *pos) {
  size_t value = 0;
  unsigned b;
  do {
    assert(*pos < size && value <= (SIZE_MAX >> 7));
    b = bytes[(*pos)++];
    value = (value << 7) | (b & 127);
  } while (b >= 128);
  return value;
}

int api_listcode(lua_State *L) {
  luaL_checktype(L, 1, LUA_TFUNCTION);
  lua_getglobal(L, "string");
  lua_getfield(L, -1, "dump");
  lua_pushvalue(L, 1);
  lua_pushboolean(L, 1);
  lua_call(L, 2, 1);
  size_t size;
  const unsigned char *bytes = (const unsigned char *)luaL_checklstring(L, -1, &size);
  /* signature, version, format, LUAC_DATA and four tagged scalar checks */
  size_t pos = 12 + 4 + 4 + 4 + 8 + 8;
  assert(size > pos && memcmp(bytes, LUA_SIGNATURE "\x55", 5) == 0);
  ++pos;  /* upvalues */
  number(bytes, size, &pos);
  number(bytes, size, &pos);
  assert(pos + 3 < size);
  unsigned params = bytes[pos], stack = bytes[pos + 2];
  pos += 3;
  size_t count = number(bytes, size, &pos);
  pos = (pos + 3) & ~(size_t)3;
  assert(pos <= size && count <= (size - pos) / 4 && count <= INT32_MAX);
  lua_createtable(L, (int)count, 2);
  lua_pushinteger(L, params);
  lua_setfield(L, -2, "numparams");
  lua_pushinteger(L, stack);
  lua_setfield(L, -2, "maxstack");
  for (size_t i = 0; i < count; i++) {
    uint32_t word;
    memcpy(&word, bytes + pos + i * 4, 4);
    unsigned op = word & 127;
    assert(op < sizeof opnames / sizeof *opnames && opnames[op]);
    char text[64];
    int n = snprintf(text, sizeof text, "%s %u %08x", opnames[op], (word >> 7) & 255, word);
    assert(n > 0 && (size_t)n < sizeof text);
    lua_pushlstring(L, text, (size_t)n);
    lua_rawseti(L, -2, (lua_Integer)i + 1);
  }
  return 1;
}
