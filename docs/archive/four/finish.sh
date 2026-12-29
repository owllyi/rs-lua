set -eo pipefail
python3 -B results.py |tee logs/summary
python3 -B render.py
cp Lua-comparison.html data/
python3 -B archive.py
ls -lh evidence.zip Lua-comparison.html
