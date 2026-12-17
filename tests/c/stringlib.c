#include "alloc.h"
#include "lauxlib.h"
#include "lualib.h"
#include <ctype.h>
#include <locale.h>
#include <stdio.h>

static void clear(lua_State *L) {
  lua_settop(L, 0);
  lua_gc(L, LUA_GCCOLLECT);
}

static void run(lua_State *L, const char *src, int count) {
  clear(L);
  int rc = luaL_loadstring(L, src);
  if (!rc) rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (rc || lua_gettop(L) != count)
    fprintf(stderr, "failed (%d, top %d): %s\n", rc, lua_gettop(L), src);
  assert(rc == LUA_OK && lua_gettop(L) == count);
}

static void rejects(lua_State *L, const char *src, const char *reason) {
  clear(L);
  assert(luaL_loadstring(L, src) == LUA_OK);
  int rc = lua_pcall(L, 0, LUA_MULTRET, 0);
  if (rc != LUA_ERRRUN) fprintf(stderr, "expected runtime error (%d): %s\n", rc, src);
  assert(rc == LUA_ERRRUN && lua_gettop(L) == 1 && lua_type(L, 1) == LUA_TSTRING);
  if (!strstr(lua_tostring(L, 1), reason))
    fprintf(stderr, "%s: expected %s, saw %s\n", src, reason, lua_tostring(L, 1));
  assert(strstr(lua_tostring(L, 1), reason));
}

static void bytes(lua_State *L, int idx, const char *s, size_t len) {
  size_t n = 0;
  assert(lua_type(L, idx) == LUA_TSTRING);
  const char *p = lua_tolstring(L, idx, &n);
  assert(n == len && !memcmp(p, s, n));
}

#define string_is(L, idx, literal) bytes(L, idx, literal, sizeof(literal) - 1)

static void open_string(lua_State *L) {
  clear(L);
  lua_pushcfunction(L, luaopen_string);
  assert(lua_pcall(L, 0, 1, 0) == LUA_OK && lua_istable(L, 1));
  lua_pushliteral(L, "any");
  assert(lua_getmetatable(L, 2));
  assert(lua_getfield(L, 3, "__index") == LUA_TTABLE && lua_rawequal(L, 4, 1));
  lua_settop(L, 1);
  lua_setglobal(L, "string");
}

static void basic(lua_State *L) {
  run(L, "local s=string.char(97,0,255,90);"
         "return s,s:len(),s:upper(),s:lower(),s:reverse(),s:sub(-3,-2),s:byte(2,-1)", 9);
  string_is(L, 1, "a\0\377Z");
  assert(lua_tointeger(L, 2) == 4);
  string_is(L, 3, "A\0\377Z"); string_is(L, 4, "a\0\377z");
  string_is(L, 5, "Z\377\0a"); string_is(L, 6, "\0\377");
  assert(lua_tointeger(L, 7) == 0 && lua_tointeger(L, 8) == 255 && lua_tointeger(L, 9) == 90);

  run(L, "return string.char(),string.len(123),string.sub(12345,'2',-2),"
         "string.rep('',3,'-'),string.rep(8,'3',2),string.rep('',9223372036854775807)", 6);
  string_is(L, 1, ""); assert(lua_tointeger(L, 2) == 3);
  string_is(L, 3, "234"); string_is(L, 4, "--");
  string_is(L, 5, "82828"); string_is(L, 6, "");

  run(L, "local min=0x8000000000000000; local max=0x7fffffffffffffff;"
         "local s='abc'; return s:sub(min,max), s:sub(max), s:sub(0,0),"
         "s:sub(1,min), s:sub(-1), s:rep(-1), s:byte(-4)", 6);
  string_is(L, 1, "abc"); string_is(L, 2, ""); string_is(L, 3, "");
  string_is(L, 4, ""); string_is(L, 5, "c"); string_is(L, 6, "");
  run(L, "return string.byte('abc',0)", 0);
  run(L, "return string.byte('abc',3,2)", 0);
  run(L, "local s=string.rep('a',100,'b');return string.char(s:byte(1,-1)):upper()", 1);
  char text[199];
  for (size_t i = 0; i < sizeof text; ++i) text[i] = i % 2 ? 'B' : 'A';
  bytes(L, 1, text, sizeof text);

  run(L, "local s='x.a.b'; local a,b=s:find('.a',1,true);"
         "local c,d=s:find('b',-1); local e,f=s:find('',6);"
         "return a,b,c,d,e,f,s:find('',7)", 7);
  assert(lua_tointeger(L, 1) == 2 && lua_tointeger(L, 2) == 3);
  assert(lua_tointeger(L, 3) == 5 && lua_tointeger(L, 4) == 5);
  assert(lua_tointeger(L, 5) == 6 && lua_tointeger(L, 6) == 5 && lua_isnil(L, 7));
  run(L, "local s=string.char(0,1,0,2);return s:find(string.char(0,2))", 2);
  assert(lua_tointeger(L, 1) == 3 && lua_tointeger(L, 2) == 4);

  run(L, "return '40'+2,'44'-'2',6*'7','85'//'2','85'%'43',-'42','84'/2,'2'^'3'", 8);
  for (int i = 1; i <= 5; ++i) assert(lua_isinteger(L, i) && lua_tointeger(L, i) == 42);
  assert(lua_tointeger(L, 6) == -42 && lua_tonumber(L, 7) == 42 && lua_tonumber(L, 8) == 8);
  rejects(L, "return string.len({})", "string expected");
  rejects(L, "return string.char(-1)", "value out of range");
  rejects(L, "return string.char(1,256)", "value out of range");
  rejects(L, "return string.char(1.25)", "integer representation");
  rejects(L, "return string.sub('a')", "number expected");
  rejects(L, "return string.rep('aa',9223372036854775807)", "too large");
  rejects(L, "return string.rep('x',0,{})", "string expected");
  rejects(L, "return string.dump(string.byte)", "Lua function expected");
}

typedef struct { char data[8192]; size_t size; } Dump;

static int write_chunk(lua_State *L, const void *p, size_t n, void *ud) {
  (void)L;
  Dump *d = ud;
  if (n) {
    assert(n <= sizeof d->data - d->size);
    memcpy(d->data + d->size, p, n);
    d->size += n;
  }
  return 0;
}

static void dumps(lua_State *L) {
  for (int strip = 0; strip < 2; ++strip) {
    run(L, "return function(n) return n+2 end", 1);
    Dump d = {{0}, 0};
    assert(lua_dump(L, write_chunk, &d, strip) == 0);
    lua_getglobal(L, "string");
    lua_getfield(L, 2, "dump"); lua_pushvalue(L, 1); lua_pushboolean(L, strip);
    assert(lua_pcall(L, 2, 1, 0) == LUA_OK);
    bytes(L, 3, d.data, d.size);
    assert(luaL_loadbufferx(L, lua_tostring(L, 3), d.size, "=dump", "b") == LUA_OK);
    lua_pushinteger(L, 40);
    assert(lua_pcall(L, 1, 1, 0) == LUA_OK && lua_tointeger(L, -1) == 42);
  }
}

static int setmeta(lua_State *L) {
  assert(lua_gettop(L) == 2 && lua_istable(L, 1) && lua_istable(L, 2));
  lua_setmetatable(L, 1);
  return 1;
}

static int replace(lua_State *L) {
  assert(lua_gettop(L) == 3 && lua_checkstack(L, 2000));
  lua_gc(L, LUA_GCCOLLECT);
  assert(lua_tointeger(L, 3) - lua_tointeger(L, 1) == (lua_Integer)lua_rawlen(L, 2));
  lua_pushinteger(L, lua_tointeger(L, 1));
  return 1;
}

static int fail(lua_State *L) {
  lua_getglobal(L, "marker");
  return lua_error(L);
}

static void matching(lua_State *L) {
  run(L, "return ('a 12=ab!'):find('()(%d+)=(%a+)()')", 6);
  assert(lua_tointeger(L, 1) == 3 && lua_tointeger(L, 2) == 7);
  assert(lua_tointeger(L, 3) == 3 && lua_tointeger(L, 6) == 8);
  string_is(L, 4, "12"); string_is(L, 5, "ab");
  run(L, "return ('x(1(2)3)y'):match('%b()'), ('==X=='):match('^(=*)X%1$'),"
         "('aabbaxxb'):match('a.-b'), ('aabbaxxb'):match('a.*b'),"
         "('aaa'):match('^aa?a?a$'), ('a2'):match('^%d+',2)", 6);
  string_is(L, 1, "(1(2)3)"); string_is(L, 2, "==");
  string_is(L, 3, "aab"); string_is(L, 4, "aabbaxxb");
  string_is(L, 5, "aaa"); string_is(L, 6, "2");

  run(L, "local z=string.char(0); local s='x'..z..'ab';"
         "return s:match('%z%l+'),s:match('%b'..z..'b'), s:match('%'..z),"
         "s:match('[^x%z]+'), ('x]%AZ'):match('[]%%]+'), s:find(z..'.')", 7);
  string_is(L, 1, "\0ab"); string_is(L, 2, "\0ab"); string_is(L, 3, "\0");
  string_is(L, 4, "ab"); string_is(L, 5, "]%");
  assert(lua_tointeger(L, 6) == 2 && lua_tointeger(L, 7) == 3);

  run(L, "return ('abc 123'):match('%f[%d]%d+%f[%D]'), ('ab'):match('()$'),"
         "('abc'):match('z['), ('abc'):find('[',5)", 4);
  string_is(L, 1, "123");
  assert(lua_tointeger(L, 2) == 3 && lua_isnil(L, 3) && lua_isnil(L, 4));

  run(L, "local n=0; for i,w in ('a11b22'):gmatch('()(%d+)',-3) do"
         " n=n+i+w end; return n", 1);
  assert(lua_tointeger(L, 1) == 27);
  run(L, "local t=('abc'):gmatch('()'); return t(),t(),t(),t(),t()", 4);
  for (int i = 1; i <= 4; ++i) assert(lua_tointeger(L, i) == i);
  run(L, "local a=('abc'):gmatch('%w*',4);local b=('abc'):gmatch('%w*',5);"
         "local c=('a^b'):gmatch('^');return a(),c(),b()", 2);
  string_is(L, 1, ""); string_is(L, 2, "^");

  rejects(L, "return ('a'):find('(a')", "unfinished capture");
  rejects(L, "return ('a'):find('.)')", "invalid pattern capture");
  rejects(L, "return ('a'):match('[^]')", "missing ']'");
  rejects(L, "return ('a'):match('%f')", "missing '['");
  rejects(L, "return ('a'):match('%b!')", "missing arguments");
  rejects(L, "return ('a'):match('%')", "ends with '%'");
  rejects(L, "return ('a'):match('(%1)')", "invalid capture index %1");
  rejects(L, "return ('a'):match('%0')", "invalid capture index %0");
  rejects(L, "return ('a'):match(string.rep('()',33))", "too many captures");
  run(L, "return string.rep('a',220):gmatch(string.rep('a?',220))", 1);
  for (int i = 0; i < 2; ++i) {
    lua_pushvalue(L, 1);
    assert(lua_pcall(L, 0, 1, 0) == LUA_ERRRUN);
    assert(strstr(lua_tostring(L, -1), "pattern too complex"));
    lua_pop(L, 1);
  }
}

static void substitutions(lua_State *L) {
  lua_register(L, "setmeta", setmeta);
  lua_register(L, "replace", replace);
  lua_register(L, "fail", fail);
  lua_newtable(L); lua_setglobal(L, "marker");
  run(L, "return ('abc=xyz'):gsub('(%w+)(%p)(%w+)', '%3%2%1-%%-%0')", 2);
  string_is(L, 1, "xyz=abc-%-abc=xyz"); assert(lua_tointeger(L, 2) == 1);
  run(L, "return ('a b cd'):gsub(' *','-')", 2);
  string_is(L, 1, "-a-b-c-d-"); assert(lua_tointeger(L, 2) == 5);
  run(L, "return ('01abc45de3'):gsub('%f[%d]', '.')", 2);
  string_is(L, 1, ".01abc.45de.3"); assert(lua_tointeger(L, 2) == 3);
  run(L, "return ('a b cc'):gsub('()(%w+)()',replace)", 2);
  string_is(L, 1, "1 3 5"); assert(lua_tointeger(L, 2) == 3);
  run(L, "return ('ab cd'):gsub('()%w', '%1', 3)", 2);
  string_is(L, 1, "12 4d"); assert(lua_tointeger(L, 2) == 3);
  run(L, "return ('abc'):gsub('.', '%0%1')", 2);
  string_is(L, 1, "aabbcc"); assert(lua_tointeger(L, 2) == 3);
  run(L, "return ('abc'):gsub('^.', 42)", 2);
  string_is(L, 1, "42bc"); assert(lua_tointeger(L, 2) == 1);
  run(L, "return ('abc'):gsub('.', {a='A',b=false,c=42})", 2);
  string_is(L, 1, "Ab42"); assert(lua_tointeger(L, 2) == 3);
  run(L, "return ('abc'):gsub('().', {'Y','X'})", 2);
  string_is(L, 1, "YXc"); assert(lua_tointeger(L, 2) == 3);
  run(L, "local m={__index=function(_,s) return s:upper() end};"
         "return ('a bb c'):gsub('%w%w+',setmeta({},m))", 2);
  string_is(L, 1, "a BB c"); assert(lua_tointeger(L, 2) == 1);
  run(L, "local function f(t) return t:gsub('.','%0%0') end;"
         "return ('ab'):gsub('.',f)", 2);
  string_is(L, 1, "aabb"); assert(lua_tointeger(L, 2) == 2);
  run(L, "local s=string.rep('a',300); local r,n=s:gsub('.',function() return nil end);"
         "return s,r,n,s:gsub('.','aaa')", 5);
  assert(lua_tostring(L, 1) == lua_tostring(L, 2));
  assert(lua_tointeger(L, 3) == 300 && lua_rawlen(L, 4) == 900 && lua_tointeger(L, 5) == 300);

  rejects(L, "return ('a'):gsub('.', '%2')", "invalid capture index %2");
  rejects(L, "return ('a'):gsub('.', '%x')", "invalid use of '%'");
  rejects(L, "return ('a'):gsub('.', '%')", "invalid use of '%'");
  rejects(L, "return ('a'):gsub('.', {a={}})", "invalid replacement value (a table)");
  rejects(L, "return ('a'):gsub('.', false)", "string/function/table expected");
  clear(L);
  assert(luaL_loadstring(L, "return ('abc'):gsub('.',fail)") == LUA_OK);
  assert(lua_pcall(L, 0, 1, 0) == LUA_ERRRUN);
  lua_getglobal(L, "marker");
  assert(lua_rawequal(L, 1, 2));
}

static void packing(lua_State *L) {
  run(L, "return string.packsize('!xXi16')", 1);
  assert(lua_tointeger(L, 1) == (lua_Integer)_Alignof(union { LUAI_MAXALIGN; }));

  run(L, "local s=string.pack('>i2 <I2 bB',-2,258,-1,255);"
         "return s,string.unpack('>i2 <I2 bB',s)", 6);
  string_is(L, 1, "\377\376\2\1\377\377");
  assert(lua_tointeger(L, 2) == -2 && lua_tointeger(L, 3) == 258);
  assert(lua_tointeger(L, 4) == -1 && lua_tointeger(L, 5) == 255 && lua_tointeger(L, 6) == 7);

  run(L, "local fmt='>!8 b Xh i4 i8 c1 Xi8'; local s=string.pack(fmt,-12,100,200,'x');"
         "return s,string.packsize(fmt),string.unpack(fmt,s)", 7);
  string_is(L, 1, "\364\0\0\0\0\0\0\144\0\0\0\0\0\0\0\310x\0\0\0\0\0\0\0");
  assert(lua_tointeger(L, 2) == 24 && lua_tointeger(L, 3) == -12);
  assert(lua_tointeger(L, 4) == 100 && lua_tointeger(L, 5) == 200);
  string_is(L, 6, "x"); assert(lua_tointeger(L, 7) == 25);

  run(L, "local f='>s2 z c4 c0'; local s=string.pack(f,string.char(0,254),'abc','z','');"
         "return s,string.unpack(f,s)", 6);
  string_is(L, 1, "\0\2\0\376abc\0z\0\0\0");
  string_is(L, 2, "\0\376"); string_is(L, 3, "abc"); string_is(L, 4, "z\0\0\0");
  string_is(L, 5, ""); assert(lua_tointeger(L, 6) == 13);

  run(L, "local f='<f >d =n'; return string.unpack(f,string.pack(f,-1.5,1.25,2.5))", 4);
  assert(lua_tonumber(L, 1) == -1.5 && lua_tonumber(L, 2) == 1.25);
  assert(lua_tonumber(L, 3) == 2.5 && lua_tointeger(L, 4) == 21);
  run(L, "return string.unpack('!4 i4',string.pack('i4i4',42,84),-7)", 2);
  assert(lua_tointeger(L, 1) == 84 && lua_tointeger(L, 2) == 9);
  run(L, "return string.packsize('c9223372036854775798'), string.packsize('!16xXi16')", 2);
  assert(lua_tointeger(L, 1) == LUA_MAXINTEGER - 9 && lua_tointeger(L, 2) == 16);

  run(L, "for n=1,16 do local fi='>i'..n; local fu='<I'..n;"
         "if string.unpack(fi,string.pack(fi,-1))~=-1 then return n end;"
         "if string.unpack(fu,string.pack(fu,255))~=255 then return n end end;"
         "return string.unpack('>I16',string.pack('>I16',-1))", 2);
  assert(lua_tointeger(L, 1) == -1 && lua_tointeger(L, 2) == 17);
  run(L, "return string.unpack(string.rep('B',150),string.rep('a',150))", 151);
  for (int i = 1; i <= 150; ++i) assert(lua_tointeger(L, i) == 97);
  assert(lua_tointeger(L, 151) == 151);

  rejects(L, "return string.pack('b',128)", "integer overflow");
  rejects(L, "return string.pack('I3',-1)", "unsigned overflow");
  rejects(L, "return string.pack('i17',0)", "out of limits");
  rejects(L, "return string.pack('Xc4')", "invalid next option");
  rejects(L, "return string.pack('c','')", "missing size");
  rejects(L, "return string.pack('z',string.char(0))", "contains zeros");
  rejects(L, "return string.pack('s1',string.rep('a',256))", "does not fit");
  rejects(L, "return string.packsize('!4i3')", "not power of 2");
  rejects(L, "return string.packsize('s')", "variable-length");
  rejects(L, "return string.packsize('c9223372036854775798c10')", "too large");
  rejects(L, "return string.unpack('c0','',2)", "initial position");
  rejects(L, "return string.unpack('s1','a')", "too short");
  rejects(L, "return string.unpack('z','a')", "unfinished string");
  rejects(L, "return string.unpack('i16',string.rep('a',16))", "does not fit");
}

static void formatting(lua_State *L) {
  run(L, "return string.format('%% %010d %-5s %#x %u %o %02X',-42,'ab',255,-1,9,10)", 1);
  string_is(L, 1, "% -000000042 ab    0xff 18446744073709551615 11 0A");
  run(L, "return string.format('%.2f %+.3G %.2e %a %A %c',12.25,1.5,100,1.5,-1,0)", 1);
  string_is(L, 1, "12.25 +1.5 1.00e+02 0x1.8p+0 -0X1P+0 \0");
  run(L, "return string.format('%s %.3s %-5.1s %s',nil,false,'abc',true),"
         "string.format('%10p/%-10p',nil,1),string.format('%.20s',string.rep('x',2000))", 3);
  string_is(L, 1, "nil fal a     true");
  string_is(L, 2, "    (null)/(null)    ");
  string_is(L, 3, "xxxxxxxxxxxxxxxxxxxx");
  run(L, "local z=string.char(0);return string.format(z..'%s'..z,'a'..z..'b'),"
         "string.format('%q',string.char(0,1,2,51,5,0,57,10,34,92,255))", 2);
  string_is(L, 1, "\0a\0b\0");
  string_is(L, 2, "\"\\0\\1\\0023\\5\\0009\\\n\\\"\\\\\377\"");
  run(L, "return string.format('%q %q %q %q %q %q %q',0x8000000000000000,-1,1.5,nil,false,true,0/0),"
         "string.format('%q %q',1/0,-1/0)", 2);
  string_is(L, 1, "0x8000000000000000 -1 0x1.8p+0 nil false true (0/0)");
  string_is(L, 2, "1e9999 -1e9999");
  run(L, "local t=setmeta({}, {__tostring=function() return 'hello' end});"
         "local u=setmeta({}, {__name='box'});"
         "return string.format('%s/%.2s/%.5s', t,t,u),"
         "string.format('%p',t)==string.format('%p',t),"
         "string.format('%p',t)~=string.format('%p',u)", 3);
  string_is(L, 1, "hello/he/box: ");
  assert(lua_toboolean(L, 2) && lua_toboolean(L, 3));
  rejects(L, "return string.format('%q',{})", "no literal");
  rejects(L, "return string.format('%#q',1)", "cannot have modifiers");
  rejects(L, "return string.format('%10s',string.char(0))", "contains zeros");
  rejects(L, "return string.format('%100.3d',1)", "invalid conversion");
  rejects(L, "return string.format('%.100d',1)", "invalid conversion");
  rejects(L, "return string.format('%+u',1)", "invalid conversion");
  rejects(L, "return string.format('%0s',1)", "invalid conversion");
  rejects(L, "return string.format('%d %d',1)", "no value");
  rejects(L, "return string.format('%'..string.rep('0',42)..'d',1)", "too long");
  rejects(L, "return string.format('%s',setmeta({}, {__tostring=function()return {} end}))",
          "'__tostring' must return a string");
}

/* Host locale changes must affect the next call, including NUL and bytes
 * above 127. Each platform always supports C. Other locales are optional. */
static void case_maps(lua_State *L) {
  static const char *const locales[] = {
    "C", "C.utf8", "tr_TR", "tr_TR.utf8", "fr_FR", "de_DE", "ru_RU", "en_US", "C"
  };
  char input[5 * 256], expected[sizeof input];
  for (size_t i = 0; i < sizeof input; ++i) input[i] = (char)(i % 256);
  for (size_t j = 0; j < sizeof locales / sizeof *locales; ++j) {
    if (!setlocale(LC_CTYPE, locales[j])) {
      assert(strcmp(locales[j], "C"));
      continue;
    }
    for (int upper = 0; upper <= 1; ++upper) {
      for (size_t i = 0; i < sizeof input; ++i) {
        int b = (unsigned char)input[i];
        expected[i] = (char)(upper ? toupper(b) : tolower(b));
      }
      for (size_t n = 256; n <= sizeof input; n += 1024) {
        clear(L);
        lua_getglobal(L, "string");
        lua_getfield(L, 1, upper ? "upper" : "lower");
        lua_pushlstring(L, input, n);
        assert(lua_pcall(L, 1, 1, 0) == LUA_OK);
        bytes(L, -1, expected, n);
      }
    }
  }
}

/* Results larger than the inline luaL_Buffer transfer the host allocation
 * to the Lua string. Find the exact payload address in the moving ledger. */
static void output_storage(lua_State *L, Ledger *ledger) {
  const size_t sizes[] = {127, 128, 129, 300, 1023, 1024, 1025, 1535, 1536, 1537, 4097};
  const char *names[] = {"lower", "upper", "reverse", "char", "rep"};
  char input[4097], upper[4097];
  memset(input, 'q', sizeof input);
  memset(upper, 'Q', sizeof upper);
  for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
    int n = (int)sizes[i];
    for (int op = 0; op < 5; ++op) {
      clear(L);
      assert(lua_checkstack(L, n + 4));
      lua_getglobal(L, "string");
      lua_getfield(L, 1, names[op]);
      if (op == 3) {
        for (int k = 0; k < n; ++k) lua_pushinteger(L, 'q');
      } else if (op == 4) {
        lua_pushliteral(L, "q");
        lua_pushinteger(L, n);
      } else {
        lua_pushlstring(L, input, n);
      }
      assert(lua_pcall(L, lua_gettop(L) - 2, 1, 0) == LUA_OK);
      lua_gc(L, LUA_GCCOLLECT);
      bytes(L, -1, op == 1 ? upper : input, n);
      const char *p = lua_tostring(L, -1);
      assert(!p[n]);
      int external = 0;
      for (size_t k = 0; k < ledger->live; ++k) {
        if (p != ledger->blocks[k].p) continue;
        assert(ledger->blocks[k].n == (size_t)n + 1);
        ++external;
      }
      assert(external == (n > LUAL_BUFFERSIZE));
    }
  }
}

static void allocation(lua_State *L, Ledger *mem) {
  clear(L);
  lua_getglobal(L, "string");
  lua_getfield(L, 1, "rep"); lua_pushliteral(L, "ab"); lua_pushinteger(L, 20000);
  mem->fail_at = mem->allocations + 1;
  assert(lua_pcall(L, 2, 1, 0) == LUA_ERRMEM);
  mem->fail_at = 0;
  run(L, "local s=string.rep('a',1025);return s:len()", 1);
  assert(lua_tointeger(L, 1) == 1025);
}

int main(void) {
  Ledger mem = {0};
  lua_State *L = lua_newstate(tracked_alloc, &mem, 91);
  assert(L);
  open_string(L);
  basic(L);
  dumps(L);
  matching(L);
  substitutions(L);
  packing(L);
  formatting(L);
  case_maps(L);
  output_storage(L, &mem);
  allocation(L, &mem);
  lua_close(L);
  assert(!mem.live && !mem.bytes);
  puts("string library: binary strings, methods, clipping, arithmetic, dump, patterns, substitutions, pack, format and OOM OK");
}
