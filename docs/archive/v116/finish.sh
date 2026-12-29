set -e
cd "$D"
bash steps.sh
python3 -B analysis.py
python3 -B show.py
bash inspect.sh
PYTHONPATH="$S" python3 -B profile.py
cd "$S"; python3 -B -m unittest test_order test_report >"$D/logs/tools" 2>&1
cd "$R"
cargo test --locked --no-default-features --features full,vm-profile --lib >"$D/logs/profile-unit" 2>&1
make -o build check-profile >"$D/logs/profile-cli" 2>&1
