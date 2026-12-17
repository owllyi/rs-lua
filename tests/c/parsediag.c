/* Text compiler diagnostics only. No loaded chunk is ever called. */
#include "lua.h"
#include "lauxlib.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static void checkn(lua_State *L, const char *source, size_t n, const char *message) {
  int rc = luaL_loadbufferx(L, source, n, "=parse", "t");
  assert(lua_gettop(L) == 1);
  if (!message) {
    assert(rc == LUA_OK && lua_isfunction(L, -1));
    lua_pop(L, 1);
    return;
  }
  const char *actual = lua_tostring(L, -1);
  if (rc != LUA_ERRSYNTAX || !actual || strcmp(message, actual)) {
    fprintf(stderr, "%s\nexpected %s\ngot %d %s\n", source, message, rc,
            actual ? actual : "(no message)");
    assert(0);
  }
  lua_pop(L, 1);
}

static void check(lua_State *L, const char *source, const char *message) {
  checkn(L, source, strlen(source), message);
}

static void declarations(lua_State *L) {
  check(L, "local x <XXX>\n= 10", "parse:1: unknown attribute 'XXX'");
  check(L, "do\nlocal <Bad> x = false\nend", "parse:2: unknown attribute 'Bad'");
  check(L, "local <close> a,b\n",
        "parse:1: multiple to-be-closed variables in local list");
  check(L, "local a<close>,\nb<close>\n= nil, nil",
        "parse:2: multiple to-be-closed variables in local list");
  check(L, "global <close>\n*", "parse:1: global variables cannot be to-be-closed");
  check(L, "global x<close>\n= 3", "parse:1: global variables cannot be to-be-closed");
  check(L, "global a\nreturn b\n", "parse:2: variable 'b' not declared");
  check(L, "global _ENV;return _ENV",
        "parse:1: _ENV is global when accessing variable '_ENV'");
  check(L, "global *\nglobal _ENV\nreturn missing",
        "parse:3: _ENV is global when accessing variable 'missing'");
  check(L, "local x<close> = nil\nx\n=1",
        "parse:2: attempt to assign to const variable 'x'");
  check(L, "local x<const> = 1\nreturn function()\n x\n = 2\nend",
        "parse:3: attempt to assign to const variable 'x'");
  check(L, "global <const> *\nfunction f\n() end",
        "parse:2: attempt to assign to const variable 'f'");
}

static void limits(lua_State *L) {
  char source[640] = "return 1";
  for (int i = 1; i < 255; ++i) strcat(source, ",1");
  check(L, source, "parse:1: too many returns (limit is 255) in main function near <eof>");
  strcat(source, ",1");
  check(L, source, "parse:1: too many registers (limit is 255) in main function near <eof>");
  strcpy(source, "a = f(x");
  for (int i = 0; i < 260; ++i) strcat(source, ",x");
  strcat(source, ")");
  check(L, source, "parse:1: too many registers (limit is 255) in main function near 'x'");
  strcpy(source, "f(1");
  for (int i = 1; i < 255; ++i) strcat(source, ",1");
  strcat(source, ")");
  check(L, source, "parse:1: too many registers (limit is 255) in main function near <eof>");
  strcpy(source, "function t:f(a");
  for (int i = 1; i < 202; ++i) strcat(source, ",a");
  strcat(source, ") end");
  check(L, source, "parse:1: too many local variables (limit is 200) in function at line 1 near ')'");
  strcpy(source, "local a");
  for (int i = 1; i < 200; ++i) strcat(source, ",a");
  strcat(source, "; local b<const> = 1");
  check(L, source, NULL);
  strcpy(source, "local a");
  for (int i = 1; i < 255; ++i) strcat(source, ",a");
  strcat(source, " = f()");
  check(L, source, "parse:1: too many multiple results (limit is 255) in main function near <eof>");
  strcpy(source, "return function()\nlocal x");
  for (int i = 1; i < 201; ++i) strcat(source, ",x");
  strcat(source, " end");
  check(L, source, "parse:2: too many local variables (limit is 200) in function at line 1 near 'end'");
}

static void labels(lua_State *L) {
  check(L, "goto l1; do ::l1:: end",
        "parse:1: no visible label 'l1' for <goto> at line 1");
  check(L, "do\n::l1::\nend\ngoto l1;\n",
        "parse:4: no visible label 'l1' for <goto> at line 4");
  check(L, "function foo()\ngoto l\nend\n",
        "parse:3: no visible label 'l' for <goto> at line 2");
  check(L, "::a::\n::a::",
        "parse:2: label 'a' already defined on line 2");
  check(L, "::a::\n;::a::\n; do end",
        "parse:3: label 'a' already defined on line 2");
  check(L, "::a:: do\n ::a::\nend",
        "parse:2: label 'a' already defined on line 1");
  check(L, "goto l\nlocal z\n::l::\nprint()\n",
        "parse:4: <goto l> at line 1 jumps into the scope of 'z'");
  check(L, "goto\n l\nlocal z\n::l::\nprint()\n",
        "parse:5: <goto l> at line 1 jumps into the scope of 'z'");
  check(L, "goto l\nlocal z\n::l::\n::r::\n;\nprint()\n",
        "parse:6: <goto l> at line 1 jumps into the scope of 'z'");
  check(L, "break\n",
        "parse:1: break outside loop near 'break'");
  check(L, "goto L;\nlocal x <const> = 1\n::L::\nreturn x\n",
        "parse:4: <goto L> at line 1 jumps into the scope of 'x'");
  check(L, "goto l2; global *; ::l1:: ::l2:: print(3)",
        "parse:1: <goto l2> at line 1 jumps into the scope of '*'");
  check(L, "do local bb,cc;goto l1;end\nlocal aa\n::l1:: print(3)",
        "parse:3: <goto l1> at line 1 jumps into the scope of 'aa'");
  check(L, "goto L;local y;global x\n::L::return x\n",
        "parse:2: <goto L> at line 1 jumps into the scope of 'y'");
  check(L, "goto L;global x;local y\n::L::return y\n",
        "parse:2: <goto L> at line 1 jumps into the scope of 'x'");
  check(L, "repeat\nif x then goto continue end\n local v=1\n::continue::\nuntil v",
        "parse:5: <goto continue> at line 2 jumps into the scope of 'v'");
  check(L, "goto missing\n goto l; local x;::l::return",
        "parse:2: <goto l> at line 2 jumps into the scope of 'x'");
  check(L, "repeat global x until y",
        "parse:1: variable 'y' not declared");
  check(L, "goto l; local x = 1; ::l::;", NULL);
  check(L, "::l:: local f = function() ::l:: return true end", NULL);
  check(L, "repeat local a <const> = 1 until a", NULL);
}

static void syntax(lua_State *L) {
  check(L, "for x do",
        "parse:1: '=' or 'in' expected near 'do'");
  check(L, "x:call",
        "parse:1: function arguments expected near <eof>");
  check(L, "if x then",
        "parse:1: 'end' expected near <eof>");
  check(L, "if x then\n",
        "parse:2: 'end' expected (to close 'if' at line 1) near <eof>");
  check(L, "repeat\n",
        "parse:2: 'until' expected (to close 'repeat' at line 1) near <eof>");
  check(L, "do\n",
        "parse:2: 'end' expected (to close 'do' at line 1) near <eof>");
  check(L, "while x do\nelse",
        "parse:2: 'end' expected (to close 'while' at line 1) near 'else'");
  check(L, "for\nk,v in pairs(t) do\n",
        "parse:3: 'end' expected (to close 'for' at line 1) near <eof>");
  check(L, "for i=1,10 do\n",
        "parse:2: 'end' expected (to close 'for' at line 1) near <eof>");
  check(L, "return function()\n",
        "parse:2: 'end' expected (to close 'function' at line 1) near <eof>");
  check(L, "function f(\n",
        "parse:2: <name> or '...' expected near <eof>");
  check(L, "local function f(a,) end",
        "parse:1: <name> or '...' expected near ')'");
  check(L, "function f() return ... end",
        "parse:1: cannot use '...' outside a vararg function near '...'");
  check(L, "return (\n1",
        "parse:2: ')' expected (to close '(' at line 1) near <eof>");
  check(L, "f (\n1\n2\n)",
        "parse:3: ')' expected (to close '(' at line 1) near '2'");
  check(L, "f(\nx()\n",
        "parse:3: ')' expected (to close '(' at line 1) near <eof>");
  check(L, "local a={\n1\n",
        "parse:3: '}' expected (to close '{' at line 1) near <eof>");
  check(L, "local a={1",
        "parse:1: '}' expected near <eof>");
  check(L, "syntax error",
        "parse:1: syntax error near 'error'");
  check(L, "f()=2",
        "parse:1: syntax error near '='");
  check(L, "(x)=2",
        "parse:1: syntax error near '='");
  check(L, "a, f() = 1, 2",
        "parse:1: syntax error near '='");
  check(L, "a,b",
        "parse:1: '=' expected near <eof>");
  check(L, "a,(b.x)", "parse:1: syntax error near <eof>");
  check(L, "a,(b).x = 1,2", NULL);
  check(L, "local x<const> = 1\nx",
        "parse:2: syntax error near <eof>");
  check(L, "local x =\n{\n1,\n2\n3",
        "parse:5: '}' expected (to close '{' at line 2) near '3'");
}

static void overflow(lua_State *L, const char *source) {
  int rc = luaL_loadbufferx(L, source, strlen(source), "=parse", "t");
  assert(rc == LUA_ERRRUN && lua_gettop(L) == 1);
  assert(strcmp(lua_tostring(L, -1), "C stack overflow") == 0);
  lua_pop(L, 1);
}

static void nesting(lua_State *L) {
  char source[4150] = "";
  for (int i = 0; i < 180; ++i) strcat(source, "function f() ");
  for (int i = 0; i < 180; ++i) strcat(source, "end ");
  check(L, source, NULL);
  source[0] = 0;
  for (int i = 0; i < 220; ++i) strcat(source, "function f() ");
  for (int i = 0; i < 220; ++i) strcat(source, "end ");
  overflow(L, source);
  strcpy(source, "global a");
  for (int i = 1; i < 197; ++i) strcat(source, ",a");
  size_t prefix = strlen(source);
  strcpy(source + prefix, " = 1");
  check(L, source, NULL);
  strcpy(source + prefix, " = 1+2");
  overflow(L, source);
  strcpy(source + prefix, ",a = 1");
  overflow(L, source);
  strcpy(source + prefix, ",a");
  check(L, source, NULL);
}

static void upvalues(lua_State *L) {
  char source[4096] = "local function outer()\nlocal ", item[32];
  for (int i = 1; i <= 127; ++i) {
    snprintf(item, sizeof item, "a%d,", i);
    strcat(source, item);
  }
  strcat(source, "b,c\nlocal function middle()\nlocal ");
  for (int i = 1; i <= 127; ++i) {
    snprintf(item, sizeof item, "b%d,", i);
    strcat(source, item);
  }
  strcat(source, "b\nfunction inner() return b+c");
  for (int i = 1; i <= 126; ++i) {
    snprintf(item, sizeof item, "+a%d+b%d", i, i);
    strcat(source, item);
  }
  strcat(source, "+a127+");
  size_t prefix = strlen(source);
  strcat(source, "b127\nend end end");
  check(L, source,
        "parse:6: too many upvalues (limit is 255) in function at line 5 near 'end'");
  strcpy(source + prefix, "\nfunction()\nreturn b127\nend\nend end end");
  check(L, source,
        "parse:8: too many upvalues (limit is 255) in function at line 5 near 'end'");
}

static void lexer(lua_State *L) {
  check(L, "return \"abc\\x5\"",
        "parse:1: hexadecimal digit expected near '\"abc\\x5\"'");
  check(L, "return \"abc\\x",
        "parse:1: hexadecimal digit expected near '\"abc\\x'");
  check(L, "return \"\\g\"",
        "parse:1: invalid escape sequence near '\"\\g'");
  check(L, "return \"\\999\"",
        "parse:1: decimal escape too large near '\"\\999\"'");
  check(L, "return \"abc\\u{100000000}\"",
        "parse:1: UTF-8 value too large near '\"abc\\u{100000000'");
  check(L, "return \"abc\\u11r\"",
        "parse:1: missing '{' near '\"abc\\u1'");
  check(L, "return \"abc\\u\"",
        "parse:1: missing '{' near '\"abc\\u\"'");
  check(L, "return \"abc\\u{11r\"",
        "parse:1: missing '}' near '\"abc\\u{11r'");
  check(L, "return \"abc\\u{11\"",
        "parse:1: missing '}' near '\"abc\\u{11\"'");
  check(L, "return \"abc\\u{11",
        "parse:1: missing '}' near '\"abc\\u{11'");
  check(L, "return \"abc\\u{r\"",
        "parse:1: hexadecimal digit expected near '\"abc\\u{r'");
  check(L, "return \"a\\z\n  b\\q\"",
        "parse:2: invalid escape sequence near '\"ab\\q'");
  check(L, "return \"a\\x32\\999\"",
        "parse:1: decimal escape too large near '\"a2\\999\"'");
  check(L, "return \"a\\0b\\x\"",
        "parse:1: hexadecimal digit expected near '\"a'");
  check(L, "return \"a\\t\\u{z\"",
        "parse:1: hexadecimal digit expected near '\"a\t\\u{z'");
  check(L, "return [=x]",
        "parse:1: invalid long string delimiter near '[='");
  check(L, "return [===",
        "parse:1: invalid long string delimiter near '[==='");
  check(L, "\n\n--[=[\nhello\n",
        "parse:5: unfinished long comment (starting at line 3) near <eof>");
  check(L, "local x=\n[=[\nabc",
        "parse:3: unfinished long string (starting at line 2) near <eof>");
  check(L, "return \"a\\tb\n",
        "parse:1: unfinished string near '\"a\tb'");
  check(L, "return \"unfinished",
        "parse:1: unfinished string near <eof>");
  check(L, "'a\\xFF'",
        "parse:1: unexpected symbol near ''a\377''");
  check(L, "[[\nA\r\nB]]",
        "parse:3: unexpected symbol near '[[A\nB]]'");
  check(L, "return .0xff",
        "parse:1: malformed number near '.0xff'");
  check(L, "return 0xep-p",
        "parse:1: malformed number near '0xep-p'");
  check(L, "return 1print()",
        "parse:1: malformed number near '1p'");
  check(L, "a\001a = 1",
        "parse:1: syntax error near '<\\1>'");
  check(L, "\377a = 1",
        "parse:1: unexpected symbol near '<\\255>'");
  checkn(L, "a\0 = 1", 6, "parse:1: syntax error");
}

int main(void) {
  lua_State *L = luaL_newstate();
  assert(L);
  declarations(L);
  limits(L);
  labels(L);
  syntax(L);
  nesting(L);
  upvalues(L);
  lexer(L);
  lua_close(L);
  puts("parser diagnostics OK");
}
