#version 450
layout(location=0) in vec3 pos;
layout(location=1) in vec3 pigment;
layout(location=2) in vec4 data;
layout(set=0,binding=1,std140) uniform Scene{mat4 vp;vec4 eye;vec4 film;vec4 layoutInfo;vec4 extra;} s;
layout(location=0) out vec3 color;
layout(location=1) out vec2 uv;
layout(location=2) flat out int kind;
layout(location=3) out vec3 world;
layout(location=4) flat out vec3 bounce;
#if SURFACE
layout(set=1,binding=0) uniform sampler2D movie;
#endif
// A few broad screen samples tint the interior without a CPU readback. The
// result is the same everywhere in a frame, so read the film per vertex
// instead of four times for every pixel of the room.
vec3 tint(){
#if SURFACE
 return (textureLod(movie,vec2(.23,.57)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.46,.38)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.67,.67)*s.extra.xy,0.).rgb+
         textureLod(movie,vec2(.81,.4)*s.extra.xy,0.).rgb)*.25;
#else
 return vec3(.17,.16,.21);
#endif
}
void main(){
 gl_Position=s.vp*vec4(pos,1.);world=pos; color=pigment;uv=data.xy;kind=int(data.z);
 bounce=kind==0||kind==4||kind==11?tint():vec3(0.);
}
