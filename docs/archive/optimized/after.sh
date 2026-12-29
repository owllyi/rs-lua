set -eo pipefail
PYTHONPATH="$A/tools" python3 -B "$D/short.py" | tee "$D/short.log"
"$LUA_SRC/lua" -E "$D/random.lua" > "$D/random-c.log"
target/release/lua -E "$D/random.lua" > "$D/random.log"
cmp "$D/random"{-c,}.log
make -o build check-architecture check-library-calls >"$D/arch.log"
git diff --check
echo passed
