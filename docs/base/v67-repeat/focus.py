"""Independent longer samples for three previous risks and five noisy controls."""
import sys
sys.path.insert(0,sys.argv.pop(1))
import run
run.GROUPS={"retest":"motion combat packet routing csv scheduler skew"}
run.LIBS={"base64":run.LIBS["base64"]}
run.main()
