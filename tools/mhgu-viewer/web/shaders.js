// WebGL 2. All transforms are column-major. Texture RGB is displayed in its
// authored space, with a studio light on solid surfaces only.
export const meshVertex = `#version 300 es
precision highp float;
layout(location=0) in vec3 position;
layout(location=1) in vec3 normal;
layout(location=2) in vec2 uv;
layout(location=3) in vec4 color;
layout(location=4) in vec4 joints;
layout(location=5) in vec4 weights;
uniform mat4 camera, world;
uniform highp sampler2D palette;
uniform bool skinned, painted;
out vec3 point, n;
out vec2 st;
out vec4 vertexColor;

mat4 bone(float index) {
    int i = int(index);
    return mat4(texelFetch(palette, ivec2(0,i),0), texelFetch(palette,ivec2(1,i),0),
                texelFetch(palette, ivec2(2,i),0), texelFetch(palette,ivec2(3,i),0));
}
void main() {
    mat4 model = world;
    if (skinned) {
        model *= bone(joints.x)*weights.x + bone(joints.y)*weights.y
               + bone(joints.z)*weights.z + bone(joints.w)*weights.w;
    }
    point = (model * vec4(position,1.)).xyz;
    n = mat3(model) * normal;
    st = uv;
    // GU model particles store neutral white at ~0.5 (model::particle_rgba).
    vertexColor = painted ? vec4(min(color.rgb / (1.001 - color.rgb), vec3(1.)), color.a) : vec4(1.);
    gl_Position = camera * vec4(point,1.);
}
`;

export const meshFragment = `#version 300 es
precision highp float;
in vec3 point, n;
in vec2 st;
in vec4 vertexColor;
uniform sampler2D albedo;
uniform vec3 eye;
uniform vec2 scroll, uvScale;
uniform vec4 tint;
uniform float ambient, cutoff;
uniform bool unlit, mask, solid, shadow, wire;
out vec4 result;
void main() {
    vec4 surface = texture(albedo, st * uvScale + scroll);
    if ((mask && surface.a < cutoff) || tint.a < .002) discard;
    if (shadow) {
        result = vec4(1.);
        return;
    }
    vec4 base = vec4(surface.rgb, solid ? 1. : surface.a) * tint * vertexColor;
    if (base.a < .002) discard;
    if (wire) {
        result = vec4(.38,.87,.79, .86);
    } else if (unlit) {
        result = base;
    } else {
        vec3 N = normalize(n);
        if (dot(n,n) < .0001) N = normalize(cross(dFdx(point),dFdy(point)));
        vec3 V = normalize(eye-point);
        if (dot(N,V)<0.) N = -N;
        vec3 key = normalize(vec3(.44, .85, .52));
        float soft = max(dot(N, key), 0.);
        float rim = pow(1. - clamp(dot(V,N), 0., 1.), 3.);
        float gloss = pow(max(dot(N,normalize(key+V)),0.), 26.);
        vec3 sky = mix(vec3(.55,.51,.52),vec3(.82,.86,.94), N.y*.5+.5);
        vec3 light = sky*(.80*ambient) + vec3(.69,.65,.58)*soft;
        light += vec3(.22,.27,.34)*max(0.,dot(N,normalize(vec3(-1.,.3,-.8))));
        result = vec4(base.rgb*light + gloss*.12 + rim*vec3(.12,.17,.21), base.a);
    }
}
`;

export const studioVertex = `#version 300 es
out vec2 ndc;
void main() {
    ndc = vec2(gl_VertexID==1 ? 3. : -1., gl_VertexID==2 ? 3. : -1.);
    gl_Position = vec4(ndc,0.,1.);
}
`;

export const studioFragment = `#version 300 es
precision highp float;
in vec2 ndc;
uniform vec3 eye, target;
uniform mat3 basis;
uniform vec2 fov;
uniform bool grid;
uniform float floorY, scale, spacing;
uniform sampler2D shade;
uniform mat4 projector;
out vec4 result;

float lines(vec2 p) {
    vec2 width = max(fwidth(p), vec2(.00001));
    vec2 d = abs(fract(p-.5)-.5)/width;
    return (1.-min(min(d.x,d.y),1.))*(1.-smoothstep(.2,.78,max(width.x,width.y)));
}
void main() {
    float v = length((ndc-vec2(0.,.08))*vec2(.71,.82));
    vec3 rgb = mix(vec3(.155,.19,.235),vec3(.057,.072,.095),smoothstep(.0,1.15,v));
    if (grid) {
        vec3 dir = basis * vec3(ndc*fov,-1.);
        float t = (floorY-eye.y) / (abs(dir.y) < .00001 ? -.00001 : dir.y);
        vec3 p = eye + dir*t;
        float fade = exp(-1.12*length(p.xz-target.xz)/scale);
        vec2 plane = p.xz/spacing;
        float ink = lines(plane)*.7+lines(plane*.2)*.55;
        vec2 axis = 1. - smoothstep(vec2(0.),max(fwidth(plane),vec2(.0001))*1.4,abs(plane));
        vec2 st = (projector*vec4(p,1.)).xy*.5+.5;
        float shadow = 0.;
        if (t>0. && eye.y>floorY) {
            if (all(lessThan(abs(st-.5),vec2(.49)))) {
                for(int i=-2;i<=2;i++) for(int j=-2;j<=2;j++) {
                    shadow += textureLod(shade,st+vec2(i,j)*.004,1.8).r;
                }
            }
            rgb += fade*(vec3(.21,.25,.28)*ink + axis.x*vec3(.03,.085,.18) + axis.y*vec3(.16,.045,.04));
            rgb *= 1.-shadow*.021;
        }
    }
    result = vec4(rgb,1.);
}
`;

export const lineVertex = `#version 300 es
layout(location=0) in vec3 position;
uniform mat4 camera;
void main() {
    gl_Position = camera * vec4(position,1.);
    gl_PointSize = 5.;
}
`;
export const lineFragment = `#version 300 es
precision highp float;
uniform vec4 tint;
out vec4 result;
void main() { result = tint; }
`;
