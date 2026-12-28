"""Run controlled variants of objects with the normal run.py arguments."""
import run

SETUP = """
local account={}
account.__index=account
function account:post(amount)
  self.balance=self.balance+amount
  return self.balance
end
local a=setmetatable({balance=0},account)
local post=account.post
"""
BODIES = {
    "method": "s=s+a:post(amount)",
    "direct": "s=s+account.post(a,amount)",
    "cached": "s=s+post(a,amount)",
    "fields": "a.balance=a.balance+amount s=s+a.balance",
    "scalar": "balance=balance+amount s=s+balance",
}


def main():
    source, marker, driver = run.SOURCE.partition("local fn=assert(cases[case])")
    assert marker
    source += SETUP
    for name, body in BODIES.items():
        init = "local balance=seed" if name == "scalar" else "a.balance=seed"
        source += f"""
function cases.{name}(seed)
  local a,account,post=a,account,post
  {init}
  local s=0
  for i=1,4096 do
    local amount=i%7-3
    {body}
  end
  return s
end
"""
    source += """
for seed=17,23 do
  local ref=cases.objects(seed)
  for _,name in ipairs({'method','direct','cached','fields','scalar'}) do
    assert(cases[name](seed)==ref)
  end
end
"""
    run.SOURCE = source + marker + driver
    run.GROUPS = {"factors": "objects " + " ".join(BODIES)}
    run.main()


if __name__ == "__main__":
    main()
