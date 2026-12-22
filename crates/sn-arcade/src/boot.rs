//! Build-time generator for `boot.js` keeping Rust and JS ABI offsets single-source.

use crate::protocol::{
    ARCADE_ABI_VERSION, ARCADE_MAGIC, ArcadeHeader, GAME_ID_EFFECTS, HEADER_SIZE,
};
use core::mem::offset_of;

/// Hard gzip budget for emitted `boot.js` (`4 KiB`).
pub const BOOT_JS_GZIP_HARD_CAP: usize = 4_096;

/// Render the minimal WebGL2 bootstrap JS module from Rust layout constants.
pub fn render_boot_js() -> String {
    let om = offset_of!(ArcadeHeader, magic);
    let ov = offset_of!(ArcadeHeader, abi_version);
    let oc = offset_of!(ArcadeHeader, cmd_bytes);
    let oa = offset_of!(ArcadeHeader, audio_event_count);
    let oh = offset_of!(ArcadeHeader, hud_offset);
    let ol = offset_of!(ArcadeHeader, hud_bytes);

    format!(
        r#"const MG={ARCADE_MAGIC},AB={ARCADE_ABI_VERSION},HD={HEADER_SIZE},GM={GAME_ID_EFFECTS};
const OM={om},OV={ov},OC={oc},OA={oa},OH={oh},OL={ol};
const R=document.getElementById("arcade-root"),S=document.querySelector('script[data-wasm-url]');
if(R&&S){{
const $=id=>document.getElementById(id),C=$("arcade-canvas");
const elW=$("arcade-wave"),elH=$("arcade-hp"),elS=$("arcade-score"),elF=$("arcade-focus"),elSt=$("arcade-status"),elSr=$("arcade-sram"),elRu=$("arcade-rule");
const day=Math.floor(Date.now()/86400000),dec=new TextDecoder();
let ex=null,gl=null,prog=null,U={{}},M=[],ac=null,raf=0,last=0,cls=false,pd=0,lc=255,pr=255,op=0,sum="";
if(window.matchMedia&&matchMedia("(prefers-reduced-motion:reduce)").matches)op|=1;
const dv=()=>new DataView(ex.memory.buffer);
const setC=v=>{{cls=v;R.classList.toggle("arcade-active",!v);if(v&&raf){{cancelAnimationFrame(raf);raf=0;}}else if(!v&&ex&&!raf){{last=performance.now();raf=requestAnimationFrame(frame);}}}};
const audio=()=>{{if(!ac&&window.AudioContext)ac=new AudioContext();if(ac&&ac.state==="suspended")ac.resume().catch(()=>{{}});}};
const cue=id=>{{
if(!ac||ac.state!=="running")return;
const t=ac.currentTime,o=ac.createOscillator(),g=ac.createGain(),f=ac.createBiquadFilter();
o.type=id===1||id===4||id===7?"sawtooth":"triangle";
const fq=[0,110,440,293,185,220,523,98,392][id]||220;
o.frequency.setValueAtTime(fq,t);o.frequency.exponentialRampToValueAtTime(Math.max(50,id===1?46:fq*1.2),t+.14);
f.type="lowpass";f.frequency.setValueAtTime(id===5?620:1800,t);
g.gain.setValueAtTime(.001,t);g.gain.linearRampToValueAtTime(.14,t+.012);g.gain.exponentialRampToValueAtTime(.001,t+.16);
o.connect(f);f.connect(g);g.connect(ac.destination);o.start(t);o.stop(t+.18);
}};
const mkSh=(ty,src)=>{{const s=gl.createShader(ty);gl.shaderSource(s,src);gl.compileShader(s);return s;}};
const mkPr=(vs,fs)=>{{
const p=gl.createProgram();gl.attachShader(p,mkSh(gl.VERTEX_SHADER,vs));gl.attachShader(p,mkSh(gl.FRAGMENT_SHADER,fs));
gl.linkProgram(p);if(!gl.getProgramParameter(p,gl.LINK_STATUS))return null;
U={{vp:gl.getUniformLocation(p,"uVP"),md:gl.getUniformLocation(p,"uModel"),ey:gl.getUniformLocation(p,"uEye"),co:gl.getUniformLocation(p,"uColor"),ma:gl.getUniformLocation(p,"uMat"),ti:gl.getUniformLocation(p,"uTime"),rp:gl.getUniformLocation(p,"uRipple")}};
gl.enable(gl.DEPTH_TEST);return p;
}};
const upM=(id,v,tr,ln)=>{{
const vao=gl.createVertexArray();gl.bindVertexArray(vao);
const vb=gl.createBuffer();gl.bindBuffer(gl.ARRAY_BUFFER,vb);gl.bufferData(gl.ARRAY_BUFFER,v,gl.STATIC_DRAW);
gl.enableVertexAttribArray(0);gl.vertexAttribPointer(0,3,gl.FLOAT,false,24,0);
gl.enableVertexAttribArray(1);gl.vertexAttribPointer(1,3,gl.FLOAT,false,24,12);
const tb=gl.createBuffer();gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,tb);gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,tr,gl.STATIC_DRAW);
const lb=gl.createBuffer();gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,lb);gl.bufferData(gl.ELEMENT_ARRAY_BUFFER,ln,gl.STATIC_DRAW);
gl.bindVertexArray(null);M[id]={{vao,tb,lb,tc:tr.length,lc:ln.length}};
}};
const pad=()=>{{
const gp=navigator.getGamepads&&navigator.getGamepads()[0];if(!gp)return;
if(gp.axes[0]<-.5)pd|=1;else if(gp.axes[0]>.5)pd|=2;
if(gp.buttons[7]&&gp.buttons[7].pressed)pd|=4;
if(gp.buttons[0]&&gp.buttons[0].pressed)pd|=8;
if(gp.buttons[6]&&gp.buttons[6].pressed)pd|=16;
}};
const runCmd=(p,off,end)=>{{
let c=off;const m=dv(),buf=ex.memory.buffer;
while(c<end){{
const opk=m.getUint8(c++);
if(opk===1){{gl.viewport(0,0,C.width,C.height);gl.clearColor(m.getFloat32(c,true),m.getFloat32(c+4,true),m.getFloat32(c+8,true),1);gl.clear(gl.COLOR_BUFFER_BIT|gl.DEPTH_BUFFER_BIT);c+=12;}}
else if(opk===2){{if(prog){{gl.useProgram(prog);gl.uniformMatrix4fv(U.vp,false,new Float32Array(buf.slice(c,c+64)));gl.uniform3f(U.ey,m.getFloat32(c+64,true),m.getFloat32(c+68,true),m.getFloat32(c+72,true));gl.uniform1f(U.ti,m.getFloat32(c+76,true));gl.uniform1f(U.rp,m.getFloat32(c+80,true));}}c+=84;}}
else if(opk===3){{
const id=m.getUint8(c++),md=m.getUint8(c++),ms=M[id];
if(prog&&ms){{gl.uniformMatrix4fv(U.md,false,new Float32Array(buf.slice(c,c+64)));gl.uniform4f(U.co,m.getFloat32(c+64,true),m.getFloat32(c+68,true),m.getFloat32(c+72,true),m.getFloat32(c+76,true));gl.uniform4f(U.ma,m.getFloat32(c+80,true),m.getFloat32(c+84,true),m.getFloat32(c+88,true),m.getFloat32(c+92,true));
gl.bindVertexArray(ms.vao);
if(md&1){{gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,ms.lb);gl.drawElements(gl.LINES,ms.lc,gl.UNSIGNED_SHORT,0);}}
else{{gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER,ms.tb);gl.drawElements(gl.TRIANGLES,ms.tc,gl.UNSIGNED_SHORT,0);}}}}c+=96;}}
else if(opk===4){{const vl=m.getUint32(c,true),fl=m.getUint32(c+4,true);c+=8;prog=mkPr(dec.decode(new Uint8Array(buf,c,vl)),dec.decode(new Uint8Array(buf,c+vl,fl)));c+=vl+fl;}}
else if(opk===5){{
const id=m.getUint8(c++),vc=m.getUint16(c,true),tc=m.getUint16(c+2,true),lc2=m.getUint16(c+4,true);c+=6;
const v=new Float32Array(buf.slice(c,c+vc*24));c+=vc*24;
const tr=new Uint16Array(buf.slice(c,c+tc*2));c+=tc*2;
const ln=new Uint16Array(buf.slice(c,c+lc2*2));c+=lc2*2;
upM(id,v,tr,ln);}}
else break;
}}}};
const frame=now=>{{
if(cls||!ex||!gl||document.hidden){{raf=0;return;}}
const dt=Math.min(50000,Math.max(1000,Math.round((now-last)*1000)||16667));last=now;pad();
const ip=ex.arcade_input_ptr(),im=dv();im.setUint8(ip,pd);im.setUint8(ip+1,lc);im.setUint8(ip+2,pr);im.setUint8(ip+3,op);
pd=0;lc=255;pr=255;op&=~8;ex.arcade_tick(dt);ex.arcade_render();
const p=ex.arcade_cmd_ptr(),m=dv();
if(m.getUint32(p+OM,true)!==MG||m.getUint32(p+OV,true)!==AB){{setC(true);return;}}
const na=m.getUint32(p+OA,true),cl=m.getUint32(p+OC,true);
for(let i=0;i<na;i++)cue(m.getUint8(p+HD+i));
runCmd(p,p+HD+na,p+HD+na+cl);
const ho=m.getUint32(p+OH,true),hl=m.getUint32(p+OL,true);
if(hl>0)try{{
const h=JSON.parse(dec.decode(new Uint8Array(ex.memory.buffer,p+ho,hl)));sum=h.summary||"";
if(elW)elW.textContent=h.wave;if(elH)elH.textContent=h.hp;if(elS)elS.textContent=h.score;if(elF)elF.textContent=h.focus;if(elSr)elSr.textContent=h.sram_kib;if(elRu)elRu.textContent=h.rule_sn;if(elSt)elSt.textContent=h.caption;
R.classList.toggle("arcade-veil-open",!!h.veil);R.classList.toggle("arcade-preset-open",!!h.preset);R.classList.toggle("arcade-xray-open",!!h.xray);
}}catch{{}}
raf=requestAnimationFrame(frame);
}};
const onKey=e=>{{
if(cls||!ex)return;const k=e.key.toLowerCase();
if(k==="arrowleft"||k==="a"||k==="h")pd|=1;
else if(k==="arrowright"||k==="d"||k==="l")pd|=2;
else if(k==="f"||k==="1")pd|=4;
else if(k==="p"||k==="2")pd|=8;
else if(k==="e"||k==="3")pd|=16;
else if(k===" "){{pd|=32;e.preventDefault();}}
else if(k==="x"||k==="`"){{pd|=64;e.preventDefault();}}
else if(k==="escape"){{pd|=128;document.activeElement?.blur?.();}}
}};
window.addEventListener("keydown",onKey);
C?.addEventListener("click",e=>{{const b=C.getBoundingClientRect();lc=Math.min(2,Math.max(0,Math.floor(((e.clientX-b.left)/b.width)*3)));audio();}});
R.querySelectorAll("[data-preset]").forEach(b=>b.addEventListener("click",()=>{{pr=Number(b.dataset.preset);audio();}}));
$("arcade-classic")?.addEventListener("click",()=>setC(!cls));
$("arcade-xray-btn")?.addEventListener("click",()=>{{pd|=64;audio();}});
$("arcade-copy")?.addEventListener("click",()=>{{if(sum&&navigator.clipboard)navigator.clipboard.writeText(sum).catch(()=>{{}});}});
$("arcade-start")?.addEventListener("click",()=>{{audio();op|=8;if(!raf&&ex){{last=performance.now();raf=requestAnimationFrame(frame);}}}});
(async()=>{{
gl=C?.getContext("webgl2",{{antialias:true,alpha:false}});if(!gl)return;
const res=await fetch(S.dataset.wasmUrl,S.dataset.wasmIntegrity?{{integrity:S.dataset.wasmIntegrity}}:undefined);
if(!res.ok)return;const mod=await WebAssembly.instantiate(await res.arrayBuffer(),{{}});
ex=mod.instance.exports;if(ex.arcade_init(GM,day,C.width||960,C.height||540,op)!==0)return;
C.addEventListener("webglcontextlost",e=>{{e.preventDefault();setC(true);}});
C.addEventListener("webglcontextrestored",()=>{{ex.arcade_resize(C.width||960,C.height||540);setC(false);last=performance.now();raf=requestAnimationFrame(frame);}});
document.addEventListener("visibilitychange",()=>{{if(!document.hidden&&!cls&&!raf){{last=performance.now();raf=requestAnimationFrame(frame);}}}});
setC(false);last=performance.now();raf=requestAnimationFrame(frame);
}})().catch(()=>setC(true));
}}
"#
    )
}
