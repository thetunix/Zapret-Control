/* Local, dependency-free background renderer for the Rust WebView.
 * Original shader formulas; reference palettes inspired by Oceanic and Stripe-like demos.
 * No network, pointer tracking, or external resources.
 */
'use strict';
(()=>{
 const root=document.documentElement;
 const modes=Object.freeze({oceanic:1,stripe:2});
 const allowed=new Set(['ambient','off',...Object.keys(modes)]);
 const media=matchMedia('(prefers-reduced-motion: reduce)');
 const VERT='attribute vec2 a_pos;void main(){gl_Position=vec4(a_pos,0.0,1.0);}';
 const FRAG=`
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
uniform vec2 u_size;
uniform float u_time;
uniform float u_mode;
uniform float u_strength;
// Smooth low-frequency noise for drifting colour fields. Two inexpensive octaves.
float jitter(vec2 cell){
  return fract(sin(dot(mod(cell,97.0),vec2(73.17,29.43)))*1731.53);
}
float swell(vec2 p){
  vec2 i=floor(p),f=fract(p);
  vec2 b=f*f*(3.0-2.0*f);
  float l=mix(jitter(i),jitter(i+vec2(1.0,0.0)),b.x);
  float r=mix(jitter(i+vec2(0.0,1.0)),jitter(i+vec2(1.0,1.0)),b.x);
  return mix(l,r,b.y);
}
vec3 oceanic(vec2 uv,float t){
  float x=uv.x,y=uv.y;
  float roll=0.105*sin(x*6.2+t*0.56)+0.040*sin(x*14.1-t*0.31);
  float currents=(swell(vec2(x*3.4,y*2.7-t*0.10))-0.5)*0.20
    +(swell(vec2(x*7.0+t*0.09,y*5.1))-0.5)*0.07;
  float d=clamp(y+roll+currents,0.0,1.0);
  vec3 deep=vec3(0.012,0.110,0.149);
  vec3 blue=vec3(0.106,0.424,0.659);
  vec3 aqua=vec3(0.353,0.824,0.957);
  vec3 foam=vec3(0.918,0.976,1.0);
  vec3 col=mix(deep,blue,smoothstep(0.03,0.54,d));
  col=mix(col,aqua,smoothstep(0.36,0.82,d));
  col=mix(col,foam,smoothstep(0.81,1.02,d));
  return col;
}
vec3 stripe(vec2 uv,float t){
  // Broad curved lanes with soft overlapping edges, like folded translucent colour.
  vec2 p=uv-0.5;
  float tilt=p.x*0.94+p.y*0.62;
  float bend=0.20*sin(p.y*4.4+t*0.36)+0.09*sin(p.x*3.7-t*0.25);
  float track=tilt+bend+(swell(vec2(p.x*3.3+t*0.07,p.y*3.0))-0.5)*0.12;
  float lanes=0.5+0.5*sin(track*5.7+t*0.29);
  float cross=0.5+0.5*cos((p.x-p.y)*4.3+t*0.18);
  vec3 violet=vec3(0.74,0.64,0.86);
  vec3 teal=vec3(0.48,0.76,0.77);
  vec3 white=vec3(0.96,0.94,0.98);
  vec3 col=mix(violet,teal,smoothstep(0.12,0.87,lanes));
  float fold=smoothstep(0.05,0.26,abs(track+0.18+0.12*sin(t*0.21)));
  col=mix(white,col,0.42+fold*0.58);
  col=mix(col,violet,0.25*cross);
  return col;
}
void main(){
  vec2 uv=gl_FragCoord.xy/max(u_size,vec2(1.0));
  vec3 vivid=u_mode<1.5?oceanic(uv,u_time):stripe(uv,u_time);
  // Keep the visual reference but maintain dark-theme foreground contrast.
  float edges=smoothstep(0.18,0.82,length(uv-vec2(0.50,0.54)));
  float dust=(jitter(floor(gl_FragCoord.xy))-0.5)*0.014;
  float gain=u_mode<1.5?0.39:0.31;
  float vignette=u_mode<1.5?0.11:0.075;
  vec3 dark=vec3(0.028,0.031,0.045)+vivid*(gain-vignette*edges)+dust;
  vec3 neutral=vec3(0.105,0.105,0.113);
  gl_FragColor=vec4(clamp(mix(neutral,dark,clamp(u_strength,0.0,1.0)),0.0,1.0),1.0);
}`;
 let effect='ambient', motion=true, strength=70, windowVisible=true, canvas=null, gpu=null;
 let raf=0, timer=0, clock=0, lastTick=0, frames=0, software=false, lossHandlers=null;
 const visible=()=>windowVisible&&!document.hidden;
 const animated=()=>motion&&!media.matches&&visible()&&!!modes[effect]&&!!gpu;
 function ready(flag){root.dataset.shaderReady=flag?'true':'false';}
 function stop(){
  if(raf)cancelAnimationFrame(raf);
  if(timer)clearTimeout(timer);
  raf=timer=0;lastTick=0;
 }
 function syncCss(){
  root.dataset.backgroundEffect=effect;
  root.dataset.backgroundMotion=motion?'on':'off';
  root.style.setProperty('--background-strength',String(strength/100));
  root.classList.toggle('ambient-paused',!visible());
 }
 function compile(gl,type,src){
  const shader=gl.createShader(type);
  if(!shader)throw Error('shader unavailable');
  gl.shaderSource(shader,src);gl.compileShader(shader);
  if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS)){gl.deleteShader(shader);throw Error('shader compile failed');}
  return shader;
 }
 function prepare(element){
  const gl=element.getContext('webgl',{alpha:false,antialias:false,depth:false,stencil:false,preserveDrawingBuffer:false,powerPreference:'low-power'});
  if(!gl)throw Error('WebGL unavailable');
  let v=null,f=null,program=null,buffer=null;
  try{
   v=compile(gl,gl.VERTEX_SHADER,VERT);f=compile(gl,gl.FRAGMENT_SHADER,FRAG);
   program=gl.createProgram();if(!program)throw Error('program unavailable');
   gl.attachShader(program,v);gl.attachShader(program,f);gl.linkProgram(program);
   if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error('link failed');
   gl.deleteShader(v);v=null;gl.deleteShader(f);f=null;
   buffer=gl.createBuffer();if(!buffer)throw Error('buffer unavailable');
   gl.bindBuffer(gl.ARRAY_BUFFER,buffer);gl.bufferData(gl.ARRAY_BUFFER,new Float32Array([-1,-1,3,-1,-1,3]),gl.STATIC_DRAW);
   const loc=gl.getAttribLocation(program,'a_pos');if(loc<0)throw Error('attribute unavailable');
   gl.useProgram(program);gl.enableVertexAttribArray(loc);gl.vertexAttribPointer(loc,2,gl.FLOAT,false,0,0);
   const uniforms={size:gl.getUniformLocation(program,'u_size'),time:gl.getUniformLocation(program,'u_time'),mode:gl.getUniformLocation(program,'u_mode'),strength:gl.getUniformLocation(program,'u_strength')};
   if(Object.values(uniforms).some(v=>v===null))throw Error('uniform unavailable');
   // On software drivers keep the canvas and render rate conservative.
   const debug=gl.getExtension('WEBGL_debug_renderer_info');
   const renderer=debug?String(gl.getParameter(debug.UNMASKED_RENDERER_WEBGL)):'';
   software=/swiftshader|llvmpipe|software|basic render/i.test(renderer);
   gpu={gl,program,buffer,uniforms};
  }catch(err){
   if(v)gl.deleteShader(v);if(f)gl.deleteShader(f);
   if(buffer)gl.deleteBuffer(buffer);if(program)gl.deleteProgram(program);
   throw err;
  }
 }
 function destroy(){
  stop();
  if(canvas&&lossHandlers){canvas.removeEventListener('webglcontextlost',lossHandlers.lost);canvas.removeEventListener('webglcontextrestored',lossHandlers.restored);}
  if(gpu){const {gl,program,buffer}=gpu;if(!gl.isContextLost()){gl.deleteBuffer(buffer);gl.deleteProgram(program);gl.getExtension('WEBGL_lose_context')?.loseContext();}}
  gpu=null;lossHandlers=null;software=false;
  if(canvas){canvas.remove();canvas=null;}
  ready(false);
 }
 function build(){
  if(!modes[effect]||canvas)return;
  canvas=document.createElement('canvas');
  canvas.id='ambient-shader';canvas.setAttribute('aria-hidden','true');canvas.setAttribute('role','presentation');
  document.body.prepend(canvas);
  const lost=ev=>{ev.preventDefault();stop();gpu=null;ready(false)};
  const restored=()=>{if(!modes[effect]||!canvas)return;try{prepare(canvas);syncDraw()}catch(_err){destroy();syncCss()}};
  lossHandlers={lost,restored};canvas.addEventListener('webglcontextlost',lost);canvas.addEventListener('webglcontextrestored',restored);
  try{prepare(canvas)}catch(_err){destroy();syncCss()}
 }
 function resize(){
  const w=Math.max(1,canvas.clientWidth),h=Math.max(1,canvas.clientHeight);
  const cap=software?240000:600000;
  const scale=Math.min(1,Math.sqrt(cap/(w*h)));
  const x=Math.max(1,Math.floor(w*scale)),y=Math.max(1,Math.floor(h*scale));
  if(canvas.width!==x||canvas.height!==y){canvas.width=x;canvas.height=y;}
  gpu.gl.viewport(0,0,x,y);
 }
 function draw(){
  if(!gpu||!canvas||!visible()||gpu.gl.isContextLost())return;
  resize();const {gl,uniforms}=gpu;
  gl.uniform2f(uniforms.size,canvas.width,canvas.height);
  gl.uniform1f(uniforms.time,clock);gl.uniform1f(uniforms.mode,modes[effect]);
  gl.uniform1f(uniforms.strength,strength/100);
  gl.drawArrays(gl.TRIANGLES,0,3);frames++;
  ready(true);
 }
 function schedule(){
  if(!animated()||raf||timer)return;
  const frameDelay=software?82:40;
  timer=setTimeout(()=>{timer=0;if(animated())raf=requestAnimationFrame(tick)},frameDelay);
 }
 function tick(now){
  raf=0;if(!animated())return;
  if(lastTick)clock=(clock+Math.min(0.15,(now-lastTick)/1000))%3600;
  lastTick=now;draw();schedule();
 }
 function syncDraw(){
  stop();syncCss();
  if(!visible()||!modes[effect])return;
  if(gpu){draw();schedule();}
 }
 function setPreferences(nextEffect,nextMotion,nextStrength){
  const style=allowed.has(nextEffect)?nextEffect:'ambient';
  const moving=typeof nextMotion==='boolean'?nextMotion:true;
  const amount=Number.isFinite(Number(nextStrength))?Math.max(0,Math.min(100,Math.round(Number(nextStrength)))):70;
  if(style===effect&&moving===motion&&amount===strength)return;
  const changed=style!==effect;effect=style;motion=moving;strength=amount;
  if(changed){destroy();clock=0;}
  syncCss();
  if(modes[effect]&&!canvas)build();
  syncDraw();
 }
 function setWindowVisible(show){if(windowVisible===!!show)return;windowVisible=!!show;syncDraw();}
 function getStats(){return Object.freeze({effect,frames,ready:root.dataset.shaderReady==='true',usingWebGL:!!gpu,animated:animated(),visible:visible(),bufferWidth:canvas?.width||0,bufferHeight:canvas?.height||0,strength,software});}
 window.zccBackground=Object.freeze({setPreferences,setWindowVisible,getStats});
 document.addEventListener('visibilitychange',syncDraw);
 window.addEventListener('resize',()=>{if(gpu&&visible()){draw();schedule();}},{passive:true});
 media.addEventListener?.('change',syncDraw);
 window.addEventListener('pagehide',destroy,{once:true});
 syncCss();ready(false);
})();
