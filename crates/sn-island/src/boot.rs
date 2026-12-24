//! Pure-Rust event-driven (`0 Hz` idle) ES module loader for `/learn/studio/`.

/// Zero-dependency ES module that fetches the SRI-pinned `sn_island.wasm`,
/// compiles `.sn` source strictly on user events, and leaves build-time static
/// output visible if WASM fails to load.
pub const STUDIO_BOOT_JS: &str = r#"const PRESETS=[
`pub fn add_pair(a: I64, b: I64) -> I64 ! {} {
    a + b
}
`,
`extern fn log_tick(v: I64) -> I64 ! { Io };

pub fn step(v: I64) -> I64 ! { Io } {
    log_tick(v)
}
`,
`extern fn log_tick(v: I64) -> I64 ! { Io };

pub fn leaky(v: I64) -> I64 ! {} {
    log_tick(v)
}
`,
`@crypto_leaf
pub fn kem_step() -> U64 ! {} {
    0
}
`,
`@no_trap
pub fn safe_div(n: U64, d: U64) -> U64 ! {} requires d > 0 else 0 {
    n / d
}
`,
`@no_trap
pub fn raw_div(n: U64, d: U64) -> U64 ! {} {
    n / d
}
`
];
const s=document.querySelector('script[data-island="studio"]');
const st=document.getElementById("studio-status");
const out=document.getElementById("studio-out");
const sg=document.getElementById("studio-stage");
const src=document.getElementById("sn-src");
const pre=document.getElementById("sn-preset");
const md=document.getElementById("sn-mode");
const btn=document.getElementById("sn-run");
const say=(m)=>{if(st)st.textContent=m;};
if(!s||!src||!out||!pre||!md||!btn){
  say("Studio controls unavailable; showing static compiler output.");
}else{
  const wu=s.dataset.wasmUrl||"";
  const wi=s.dataset.wasmIntegrity||"";
  if(!wu||!wi){
    say("Integrity metadata unavailable; showing static compiler output.");
  }else{
    (async()=>{
      try{
        const res=await fetch(wu,{integrity:wi,credentials:"same-origin"});
        if(!res.ok)throw new Error("HTTP "+res.status);
        const buf=await res.arrayBuffer();
        const {instance}=await WebAssembly.instantiate(buf,{});
        const ex=instance.exports;
        if(!ex.studio_init())throw new Error("init failed");
        const te=new TextEncoder();
        const td=new TextDecoder();
        const run=()=>{
          const cap=ex.studio_in_cap();
          const bytes=te.encode(src.value);
          if(bytes.length>cap){say("Input exceeds "+cap+" B cap.");return;}
          new Uint8Array(ex.memory.buffer,ex.studio_in_ptr(),cap).set(bytes,0);
          ex.studio_compile(bytes.length,+md.value||0);
          const m=ex.memory.buffer;
          const op=ex.studio_out_ptr();
          const on=ex.studio_out_len();
          out.textContent=td.decode(new Uint8Array(m,op,on));
          const sp=ex.studio_status_ptr();
          const sn=ex.studio_status_len();
          say(td.decode(new Uint8Array(m,sp,sn)));
          if(sg)sg.classList.add("studio-stage-live");
        };
        pre.addEventListener("change",()=>{
          const idx=+pre.value||0;
          if(idx>=0&&idx<PRESETS.length){src.value=PRESETS[idx];run();}
        });
        md.addEventListener("change",run);
        btn.addEventListener("click",run);
        src.addEventListener("keydown",(e)=>{if((e.ctrlKey||e.metaKey)&&e.key==="Enter"){e.preventDefault();run();}});
        run();
      }catch(e){
        say("WASM studio failed ("+(e&&e.message?e.message:"error")+"); showing static output.");
      }
    })();
  }
}
"#;
