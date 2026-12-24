import sys
sys.path.insert(0,sys.argv.pop(1))
import run
run.GROUPS={"focus":"hot wide orders skew combat closure behavior churn pool join"}
run.main()
