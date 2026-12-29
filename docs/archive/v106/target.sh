set -e
LABEL=target N=14 python3 -B target.py 28 motion matrix combat join config hot small
python3 targetstats.py target
