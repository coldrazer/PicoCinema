#version 450
layout(location=0) in vec3 color;
layout(location=1) in vec2 uv;
layout(location=2) flat in int kind;
layout(location=3) in vec3 world;
layout(location=0) out vec4 outColor;
layout(set=0,binding=0) uniform sampler2D atlas;
layout(set=0,binding=1,std140) uniform Scene{mat4 vp;vec4 eye;vec4 film;vec4 layoutInfo;vec4 extra;} s;
#if SURFACE
layout(set=1,binding=0) uniform sampler2D movie;
#else
layout(set=0,binding=2,std430) readonly buffer Yuv {uint words[];};
float byteAt(uint i){return float((words[i>>2u]>>((i&3u)*8u))&255u);}
vec3 pixel(uvec2 p){
 uint stride=uint(s.film.z), offset=stride*uint(s.film.w);
 uint chroma=(p.y/2u)*(stride/2u)+p.x/2u;
 bool semi=s.layoutInfo.x>0.5;
 float y=byteAt(p.y*stride+p.x);
 float u=byteAt(offset+(semi?chroma*2u:chroma))-128.;
 float v=byteAt(offset+(semi?chroma*2u+1u:offset/4u+chroma))-128.;
 y=s.layoutInfo.z>0.5?y/255.:(y-16.)/219.;
 vec2 c=vec2(u,v)/(s.layoutInfo.z>0.5?255.:224.);
 return y+(s.layoutInfo.w>0.5?vec3(1.5748*c.y,-0.1873*c.x-0.4681*c.y,1.8556*c.x):vec3(1.402*c.y,-0.3441*c.x-0.7141*c.y,1.772*c.x));
}
#endif
vec3 film(){
 if(s.film.x<1.)return vec3(.031,.035,.06);
 float aspect=s.film.x/s.film.y*9./16.;
 vec2 q=(uv-0.5)*max(vec2(1.),vec2(1./aspect,aspect))+0.5;
 if(any(lessThan(q,vec2(0)))||any(greaterThan(q,vec2(1))))return vec3(.009);
#if SURFACE
 return textureLod(movie,q*s.extra.xy,0.).rgb;
#else
 vec2 t=clamp(q*s.film.xy-.5,vec2(0.),s.film.xy-1.);
 uvec2 a=uvec2(t),b=min(a+1u,uvec2(s.film.xy)-1u);
 vec2 f=fract(t);
 return clamp(mix(mix(pixel(a),pixel(uvec2(b.x,a.y)),f.x),mix(pixel(uvec2(a.x,b.y)),pixel(b),f.x),f.y),0.,1.);
#endif
}
// A few broad screen samples tint the interior without a CPU readback.
vec3 bounce(){
#if SURFACE
 return (textureLod(movie,vec2(.23,.57)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.46,.38)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.67,.67)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.81,.4)*s.extra.xy,0.).rgb)*.25;
#else
 return vec3(.17,.16,.21);
#endif
}
float grain(){
 vec3 p=fract(world*vec3(57.17,93.07,63.34));
 p+=dot(p,p.yzx+31.32);
 return fract((p.x+p.y)*p.z)-.5;
}
void main(){
 vec3 c=color;
 if(kind==1)c=film();
 else if(kind==4){
   float u=abs(uv.x*2.-1.), h=uv.y;
   float roll=smoothstep(.914,1.,h);
   float seam=abs(u-.79);
   float edge=1.-smoothstep(.004,.016,seam);
   float stitch=1.-smoothstep(.001,.009,abs(h-.91));
   float tuft=cos(u*16.)*.026*(1.-smoothstep(.54,.83,h));
   c*= (.18+.63*h+tuft)*(.88-.59*pow(u,6.)-.21*edge-.26*stitch);
   c+=vec3(.12,.041,.026)*exp(-seam*18.)*h;
   c+=vec3(.21,.061,.027)*roll+(.04+roll*.37+u*u*.079)*bounce();
   c*=1.-.24*exp(-abs(h-.984)*250.);
   c+=grain()*.024;
 }else if(kind==11){
   float t=uv.x*58.+.47*sin(uv.x*19.)+uv.y*sin(uv.x*12.);
   float crest=.5+.5*sin(t);
   float glow=exp(-abs(abs(world.x)-8.)*1.7-abs(world.y-1.76)*.73);
   c*=(.23+.7*crest+.22*cos(t))*(.44+.57*sin(uv.y*3.14));
   c+=glow*vec3(.81,.34,.082)*(.54+.6*crest);
   c+=bounce()*.13*crest+grain()*.022;
 }else if(kind==14){
   vec2 p=abs(fract(vec2(world.x+world.z,world.x-world.z)*4.5)-.5);
   float rail=abs(uv.x-.5);
   c*=.38+.19*smoothstep(.43,.5,max(p.x,p.y))+.38*step(.401,rail);
   c+=vec3(.54,.25,.058)*exp(-abs(rail-.38)*24.-uv.y*7.)+grain()*.033;
 }else if(kind==0){
   float w=smoothstep(8.93,9.25,abs(world.x));
   float z=abs(mod(world.z+10.35,2.)-1.);
   float y=abs(world.y-1.85);
   float lamp=w*exp(-z*4.6/(1.+.26*y)-y*.59);
   float ceiling=smoothstep(5.1,5.49,world.y);
   float cove=exp(-abs(mod(world.z+9.93+1.385,2.77)-1.385)*2.6);
   float stage=exp(-abs(world.z+9.72)*1.65-abs(world.y+3.8)*3.);
   float light=lamp+ceiling*cove*(.08+.41*smoothstep(4.,9.,abs(world.x)))+.19*stage;
   c*=.7+.23*clamp(-world.z*.1,0.,1.);
   c+=vec3(.76,.39,.126)*light;
   c+=bounce()*.17*(ceiling+w+stage)+grain()*.013;
 }else if(kind==9||kind==10){
   // Signed distance to the control outline in screen pixels.
   vec2 halfSize=.5/max(fwidth(uv),vec2(.00001));
   float radius=min(min(halfSize.x,halfSize.y),kind==10?100.:10.);
   vec2 d=abs(uv*2.-1.)*halfSize-halfSize+radius;
   if(length(max(d,0.))>radius)discard;
 }else{
   int state=int(s.layoutInfo.y);
   if((kind==5 && (state!=1&&state!=2))||(kind==6 && state!=1)||(kind==7&&state!=2)||(kind==8&&state!=3))discard;
   if(kind!=5 && texture(atlas,uv/vec2(1024.,1280.)).r<.42)discard;
 }
 outColor=vec4(s.eye.w>0.5?c:pow(max(c,vec3(0.)),vec3(2.2)),1.);
}
