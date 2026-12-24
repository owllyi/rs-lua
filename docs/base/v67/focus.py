"""Targeted replication with unrelated matrix and callback controls."""
import sys
sys.path.insert(0,sys.argv.pop(1))
import run
run.GROUPS={"focus":"matrix events parseini hot orders skew wide pool combat"}
run.main()
