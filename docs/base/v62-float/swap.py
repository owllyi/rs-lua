"""Swap the two transfer sequences without moving either call or callee."""
from pathlib import Path
import sys
s=Path(__file__).with_name("chain.S").read_text()
# Pack equal-size transfer sequences
# with a single multi-byte nop for each, after the two transfers.
s=s.replace(" mov [rsp+40],rax"," mov [rsp+40],rax\n .byte 0x0f,0x1f,0x44,0x00,0x00")
s=s.replace(" movsd [rsp+40],xmm0"," movsd [rsp+40],xmm0\n .byte 0x66,0x90")
if sys.argv[1]=="swap":
    s=s.replace("probe gpr,0\nprobe xmm,1","probe xmm,1\nprobe gpr,0")
print(s)
