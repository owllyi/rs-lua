// Linux x86-64 mechanism probe. Fixed caller and helper positions.
// mask 0 threads all updates through one slot. mask 3 rotates four slots.
.intel_syntax noprefix
.text
.macro probe name, kind
.balign 1024
.global \name
\name:
 push r12
 push r13
 push r14
 push r15
 sub rsp,88
 mov r12,rdi
 mov r13d,esi
 mov r14d,edx
 xor r15d,r15d
.balign 64
.Lagain\@:
 mov eax,r15d
 and eax,r14d
 lea r10,[r12+rax*8]
 movsd xmm3,[rip+one]
.if \kind == 0
 mov rax,[r10]
 mov [rsp+40],rax
.elseif \kind == 1
 movsd xmm0,[r10]
 movsd [rsp+40],xmm0
.else
 movsd xmm0,[r10]
.endif
 lea rcx,[rsp+56]
 call .Lhelper\@
.if \kind < 3
 mov rax,[rsp+72]
 mov [r10],rax
.else
 movsd [r10],xmm0
.endif
 inc r15d
 cmp r15d,r13d
 jb .Lagain\@
 add rsp,88
 pop r15
 pop r14
 pop r13
 pop r12
 ret
.balign 256
.Lhelper\@:
.if \kind < 2
 movsd xmm0,[rsp+48]
.endif
 addsd xmm0,xmm3
.if \kind < 3
 movsd [rcx+16],xmm0
.endif
 ret
.endm
probe gpr,0
probe xmm,1
probe regin,2
probe regboth,3
.section .rodata
one: .double 1.0
.section .note.GNU-stack,"",@progbits
