// Compile standalone with rustc. Replay integer operations, not a Lua interpreter.
#![allow(dead_code, non_camel_case_types)]
mod core {
    pub mod lstate {
        pub enum lua_State {}
    }
}
#[allow(unused_imports)]
mod ffi {
    pub mod lua {
        include!("../../src/ffi/lua.rs");
    }
}
#[path = "../../src/defs/lobject.rs"]
mod cells;
#[path = "../../src/defs/lopcodes.rs"]
mod ops;
use cells::{StackValue, TValue};
use ops::*;
use std::hint::black_box;
#[cfg(not(cpu))]
use std::time::Instant;
type Bank = [StackValue; 256];
type Pool = [i64; 256];
trait Access {
    fn get(&self, i: u8) -> TValue;
    fn set(&mut self, i: u8, v: TValue);
}
impl Access for Bank {
    #[inline(always)]
    fn get(&self, i: u8) -> TValue {
        self[i as usize].get()
    }
    #[inline(always)]
    fn set(&mut self, i: u8, v: TValue) {
        self[i as usize].set(v)
    }
}
struct Pointer<'a>(*mut StackValue, std::marker::PhantomData<&'a mut Bank>);
impl<'a> Pointer<'a> {
    fn from(bank: &'a mut Bank) -> Self {
        Self(bank.as_mut_ptr(), std::marker::PhantomData)
    }
}
impl Access for Pointer<'_> {
    // Only constructed from a live, exclusively borrowed 256-slot bank.
    // u8 is in bounds; no addresses escape or survive a resize.
    #[inline(always)]
    fn get(&self, i: u8) -> TValue {
        unsafe { (*self.0.add(i as usize)).get() }
    }
    #[inline(always)]
    fn set(&mut self, i: u8, v: TValue) {
        unsafe { (*self.0.add(i as usize)).set(v) }
    }
}
#[inline(always)]
fn operation<const O: u8>(s: &mut impl Access, i: Instruction, p: &Pool) -> u64 {
    let (a, b, c) = (i.a() as u8, i.b() as u8, i.c() as u8);
    macro_rules! int {
        ($r:expr) => {
            match s.get($r).as_integer() {
                Some(n) => n,
                None => return 2,
            }
        };
    }
    let n = match O {
        OP_MOVE => {
            s.set(a, s.get(b));
            return 0;
        }
        OP_LOADI => i.sbx(),
        OP_LOADK => p[i.bx()],
        OP_ADD => int!(b).wrapping_add(int!(c)),
        OP_ADDI => int!(b).wrapping_add(c as i64 - 127),
        OP_MULK => int!(b).wrapping_mul(p[i.c()]),
        OP_MODK => int!(b).rem_euclid(p[i.c()]),
        OP_LT => return (int!(a) < int!(b)) as u64,
        OP_FORLOOP => {
            let n = int!(a);
            if n == 0 {
                return 0;
            }
            let x = int!(a + 2).wrapping_add(int!(a + 1));
            s.set(a, TValue::integer(n.wrapping_sub(1)));
            s.set(a + 2, TValue::integer(x));
            return 1;
        }
        _ => return 2,
    };
    s.set(a, TValue::integer(n));
    0
}
macro_rules! define {
    ($($o:ident),*)=>{
        #[inline(always)]
        fn central(s:&mut impl Access,i:Instruction,p:&Pool)->u64 {
            match i.op() {$($o=>operation::<$o>(s,i,p),)* _=>2}
        }
        type Next=fn(Pointer<'_>,Instruction,&[Instruction],&Pool,u64)->u64;
        static NEXT:[Next;128]={
            let mut t=[step::<255> as Next;128];
            $(t[$o as usize]=step::<$o>;)*
            t
        };
        #[inline(never)]
        fn step<const O:u8>(mut r:Pointer<'_>,i:Instruction,rest:&[Instruction],p:&Pool,sum:u64)->u64{
            let sum=sum+operation::<O>(&mut r,i,p);
            let Some((&word,rest))=rest.split_first() else {return sum};
            let value=NEXT[word.op() as usize](r,word,rest,p,sum);
            #[cfg(no_tail)]
            black_box(value);
            value
        }
        fn chain<const K:usize>(bank:&mut Bank,code:&[Instruction],p:&Pool,n:usize)->u64{
            let mut sum=0;
            for _ in 0..n{
                for part in code.chunks(K){
                    let (first,rest)=part.split_first().unwrap();
                    sum=NEXT[first.op() as usize](Pointer::from(bank),*first,rest,p,sum);
                }
            }
            sum
        }
        fn direct<const O:u8>(mut r:Pointer<'_>,i:Instruction,p:&Pool)->u64{
            operation::<O>(&mut r,i,p)
        }
        #[inline(never)]
        fn pointer(bank:&mut Bank,code:&[Instruction],p:&Pool,n:usize)->u64{
            type F=fn(Pointer<'_>,Instruction,&Pool)->u64;
            let mut t=[direct::<255> as F;128];
            $(t[$o as usize]=direct::<$o>;)*
            let mut sum=0;
            for _ in 0..n{
                for &i in code{
                    sum+=t[i.op() as usize](Pointer::from(bank),i,p);
                }
            }
            sum
        }
        fn handlers<S:Access>()->[fn(&mut S,Instruction,&Pool)->u64;128]{
            type F<S>=fn(&mut S,Instruction,&Pool)->u64;
            let mut t=[operation::<255> as F<S>;128];
            $(t[$o as usize]=operation::<$o>;)* t
        }
    }
}
define!(
    OP_MOVE, OP_LOADI, OP_LOADK, OP_ADD, OP_ADDI, OP_MULK, OP_MODK, OP_LT, OP_FORLOOP
);
#[inline(never)]
fn run<const H: bool, S: Access>(s: &mut S, code: &[Instruction], p: &Pool, n: usize) -> u64 {
    let t = handlers::<S>();
    let mut sum = 0;
    for _ in 0..n {
        for &i in code {
            sum += if H {
                t[i.op() as usize](s, i, p)
            } else {
                central(s, i, p)
            };
        }
    }
    sum
}
#[inline(never)]
fn scheduled(bank:&mut Bank,blocks:&[&[Instruction]],p:&Pool,n:usize)->u64{
    let mut sum=0;
    for _ in 0..n {
        for block in blocks {
            let (first,rest)=block.split_first().unwrap();
            sum=NEXT[first.op() as usize](Pointer::from(bank),*first,rest,p,sum);
        }
    }
    sum
}
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut words: Vec<_> = std::fs::read(&args[1])
        .unwrap()
        .chunks_exact(4)
        .map(|b| Instruction(u32::from_le_bytes(b.try_into().unwrap())))
        .collect();
    assert!(
        words
            .iter()
            .all(|i| (i.op() != OP_FORLOOP || i.a() < 254) && (i.op() != OP_LOADK || i.bx() < 256))
    );
    if args[4].contains('s') {
        let mut x = 193u32;
        for i in (1..words.len()).rev() {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            words.swap(i, x as usize % (i + 1));
        }
    }
    if args[4].contains('f') {
        words.retain(|i| {
            matches!(
                i.op(),
                OP_MOVE
                    | OP_LOADI
                    | OP_LOADK
                    | OP_ADD
                    | OP_ADDI
                    | OP_MULK
                    | OP_MODK
                    | OP_LT
                    | OP_FORLOOP
            )
        });
    }
    let mut blocks=Vec::new();
    if let Some(policy)=match args[2].as_str() {
        "G"=>Some("ideal"), "H"=>Some("current"), "I"=>Some("lua"), _=>None
    } {
        let sizes=std::fs::read(format!("{}.{}",args[1],policy)).unwrap();
        assert!(!sizes.is_empty());
        let mut left=&words[..];
        for size in sizes.iter().cycle(){
            assert!((1..=32).contains(size));
            let (part,rest)=left.split_at(left.len().min(*size as usize));
            blocks.push(part);
            left=rest;
            if left.is_empty(){break}
        }
    }
    let mut bank: Bank = std::array::from_fn(|i| {
        let mut v = StackValue::EMPTY;
        v.set(TValue::integer(i as i64 + 1));
        v.delta = i as u16;
        v
    });
    let p: Pool = black_box(std::array::from_fn(|i| i as i64 + 1));
    let n: usize = args[3].parse().unwrap();
    #[cfg(cpu)]
    unsafe extern "C" { fn clock() -> i64; }
    #[cfg(cpu)]
    let ticks = unsafe { clock() }; // Linux x86-64, CLOCKS_PER_SEC = 1e6
    #[cfg(not(cpu))]
    let start = Instant::now();
    let sum = match &*args[2] {
        "G"|"H"|"I" => scheduled(&mut bank,&blocks,&p,n),
        "A" => run::<false, _>(&mut Pointer::from(&mut bank), &words, &p, n),
        "B" => run::<false, _>(&mut bank, &words, &p, n),
        "C" => pointer(&mut bank, &words, &p, n),
        "E" => chain::<8>(&mut bank,&words,&p,n),
        "F" => chain::<32>(&mut bank,&words,&p,n),
        "D" => run::<true, _>(&mut bank, &words, &p, n),
        _ => panic!(),
    };
    #[cfg(cpu)]
    let elapsed = (unsafe { clock() } - ticks) * 1000;
    #[cfg(not(cpu))]
    let elapsed = start.elapsed().as_nanos();
    let mut hash = sum;
    for (i, v) in bank.iter().enumerate() {
        assert_eq!(v.delta, i as u16);
        hash = hash.rotate_left(9) ^ v.get().as_integer().unwrap() as u64;
    }
    println!("{} {sum} {hash} {elapsed}", words.len());
}
