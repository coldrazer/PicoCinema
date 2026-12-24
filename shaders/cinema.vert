#version 450
layout(location=0) in vec3 pos;
layout(location=1) in vec3 pigment;
layout(location=2) in vec4 data;
layout(set=0,binding=1,std140) uniform Scene{mat4 vp;vec4 eye;vec4 film;vec4 layoutInfo;vec4 extra;} s;
layout(location=0) out vec3 color;
layout(location=1) out vec2 uv;
layout(location=2) flat out int kind;
layout(location=3) out vec3 world;
void main(){
 gl_Position=s.vp*vec4(pos,1.);world=pos; color=pigment;uv=data.xy;kind=int(data.z);
}
