#version 450
layout(location=0) in vec3 color;
layout(location=1) in vec2 uv;
layout(location=2) flat in int kind;
layout(location=3) in vec3 world;
layout(location=0) out vec4 outColor;
layout(set=0,binding=0) uniform sampler2D atlas;
layout(set=0,binding=1,std140) uniform Scene{mat4 vp;vec4 eye;vec4 film;vec4 layoutInfo;vec4 extra;} s;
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
vec3 film(){
 if(s.film.x<1.)return vec3(.031,.035,.06);
 float aspect=s.film.x/s.film.y*9./16.;
 vec2 q=(uv-0.5)*max(vec2(1.),vec2(1./aspect,aspect))+0.5;
 if(any(lessThan(q,vec2(0)))||any(greaterThan(q,vec2(1))))return vec3(.009);
 vec2 t=clamp(q*s.film.xy-.5,vec2(0.),s.film.xy-1.);
 uvec2 a=uvec2(t),b=min(a+1u,uvec2(s.film.xy)-1u);
 vec2 f=fract(t);
 return clamp(mix(mix(pixel(a),pixel(uvec2(b.x,a.y)),f.x),mix(pixel(uvec2(a.x,b.y)),pixel(b),f.x),f.y),0.,1.);
}
void main(){
 vec3 c=color;
 if(kind==1)c=film();
 else if(kind==0||kind==4){
   float w=clamp((abs(world.x)-8.85)*2.,0.,1.);
   float z=mod(world.z+10.35,2.)-1.;
   float lamp=w*exp(-abs(z)*2.3)*exp(-abs(world.y-1.85)*.72);
   float curtains=step(6.86,abs(world.x))*step(world.z,-9.72);
   float flare=curtains*exp(-abs(abs(world.x)-8.)*2.6-abs(world.y-1.76));
   c+=vec3(.55,.265,.085)*(lamp+flare);
   if(kind==4){
     float edge=abs(fract(world.x/1.06+.5)-.5);
     float height=world.y+.815-0.565*round(world.z/1.63);
     float piping=smoothstep(.004,.008,abs(edge-.34));
     c*=mix(.7,1.,piping)*(.85+.15*cos(edge*5.));
     c+=vec3(.082,.038,.052)*smoothstep(.1,.456,height);
   }
   c*=.75+.25*clamp(-world.z*.1,0.,1.);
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
