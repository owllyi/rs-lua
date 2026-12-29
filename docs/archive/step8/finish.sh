set -e
python3 -B cross.py
python3 verify.py
python3 ci.py
sha256sum bin/profile >> SHA256SUMS
python3 detail.py
