set -e
inc=${LUA_SRC:?Set LUA_SRC to official Lua 5.5.1 src}
build(){ name=$1; shift; cc -fPIC -shared -I"$inc" "$@" -lm -o "$name.so"; }
build lpeg lpeg/*/*.c
build lpeglabel lpeglabel/*/*.c
build lfs luafilesystem/*/src/lfs.c
build cjson lua-cjson/*/{lua_cjson,strbuf,fpconv}.c
build term -include unistd.h lua-term/*/core.c
