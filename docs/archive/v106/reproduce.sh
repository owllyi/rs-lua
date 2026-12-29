set -eo pipefail
mkdir -p data bin logs
chmod +x layout-cc anchor-cc
bash build.sh
bash probe.sh
bash anchor.sh
bash final.sh
bash full.sh verify 2,3 17 base-anchor ia-anchor ad-anchor a-anchor base-split
bash target.sh
python3 -B dual.py full verify
