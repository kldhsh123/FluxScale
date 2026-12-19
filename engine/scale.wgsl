override strength:f32=0.85;
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var linearSampler: sampler;
struct Vertex {
    @builtin(position) pos: vec4f,
    @location(0) uv: vec2f,
}
@vertex fn vs(@builtin(vertex_index) i:u32) -> Vertex {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Vertex(vec4f(uv * vec2f(2,-2) + vec2f(-1,1),0,1), uv);
}
fn sampleAt(uv:vec2f)->vec3f {return textureSampleLevel(src,linearSampler,uv,0).rgb;}
@fragment fn copy(v:Vertex)->@location(0) vec4f {return vec4f(sampleAt(v.uv),1);}
// Reconstruct across the smoother diagonal on high-contrast edges.
// Both triangular interpolants preserve the source texels at integer positions.
fn reconstruct(uv:vec2f, pixel:vec2f, base:vec3f)->vec3f {
    let p=uv/pixel-0.5;
    let f=fract(p);
    let origin=(floor(p)+0.5)*pixel;
    let a=sampleAt(origin);
    let b=sampleAt(origin+vec2f(pixel.x,0));
    let c=sampleAt(origin+vec2f(0,pixel.y));
    let d=sampleAt(origin+pixel);
    let ad=length(a-d);
    let bc=length(b-c);
    let first=a*(1.0-max(f.x,f.y))+d*min(f.x,f.y)
        +b*max(f.x-f.y,0.0)+c*max(f.y-f.x,0.0);
    let second=a*max(1.0-f.x-f.y,0.0)+d*max(f.x+f.y-1.0,0.0)
        +b*min(f.x,1.0-f.y)+c*min(f.y,1.0-f.x);
    let weight=0.7*abs(ad-bc)/(ad+bc+0.08);
    return mix(base,select(second,first,ad<bc),weight);
}
@fragment fn enhance(v:Vertex)->@location(0) vec4f {
    let stepSize=1.0/vec2f(textureDimensions(src));
    let x=vec2f(stepSize.x,0);
    let y=vec2f(0,stepSize.y);
    let base=sampleAt(v.uv);
    let upscale=abs(dpdx(v.uv.x))<stepSize.x;
    var c=base;
    if(upscale){c=reconstruct(v.uv,stepSize,base);}
    if(strength<=0.0){return vec4f(c,1);}
    let l=sampleAt(v.uv-x);
    let r=sampleAt(v.uv+x);
    let u=sampleAt(v.uv-y);
    let d=sampleAt(v.uv+y);
    let lo=min(c,min(min(l,r),min(u,d)));
    let hi=max(c,max(max(l,r),max(u,d)));
    let gain=strength/(1.0+2.0*(hi-lo));
    return vec4f(clamp(c+gain*(c-0.25*(l+r+u+d)),lo,hi),1);
}

// Keep the same crop on source, generated and corrected frames to avoid zoom pulses.
@vertex fn guarded(@builtin(vertex_index) i:u32) -> Vertex {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Vertex(vec4f(uv * vec2f(2,-2) + vec2f(-1,1),0,1), (uv-0.5)*0.97+0.5);
}

@fragment fn overlay(v:Vertex)->@location(0) vec4f {
    return textureSampleLevel(src,linearSampler,v.uv,0);
}
fn lanczosWeights(f:f32)->vec4f{
    let d=vec4f(1.0+f,f,1.0-f,2.0-f);
    let a=max(d*3.14159265,vec4f(0.0001));
    return 2.0*sin(a)*sin(a*0.5)/(a*a);
}
@fragment fn lanczos(v:Vertex)->@location(0) vec4f {
    let size=vec2f(textureDimensions(src));
    let invSize=1.0/size;
    let p=v.uv*size-0.5;
    let base=floor(p);
    let f=p-base;
    let wx=lanczosWeights(f.x);
    let wy=lanczosWeights(f.y);
    let norm=dot(wx,vec4f(1.0))*dot(wy,vec4f(1.0));
    var total=vec3f(0);
    for(var j=0;j<4;j++){
        let y=(base.y+f32(j)-0.5)*invSize.y;
        var row=vec3f(0);
        for(var i=0;i<4;i++){
            row+=sampleAt(vec2f((base.x+f32(i)-0.5)*invSize.x,y))*wx[i];
        }
        total+=row*wy[j];
    }
    return vec4f(clamp(total/norm,vec3f(0),vec3f(1)),1);
}

// Compand scRGB for FlyHigh's normalized 8-bit input and SDR spatial filters.
// Reserve one tenth of the range for negative wide-gamut channel values.
@fragment fn pack_hdr(v:Vertex)->@location(0) vec4f {
    let c=sampleAt(v.uv);
    return vec4f(saturate((sign(c)*log2(1.0+abs(c)*4.0)+1.0)/10.0),1);
}
@fragment fn unpack_hdr(v:Vertex)->@location(0) vec4f {
    let c=sampleAt(v.uv)*10.0-1.0;
    return vec4f(select(vec3f(0),sign(c)*(exp2(abs(c))-1.0)*0.25,c>vec3f(-1)),1);
}

@group(0) @binding(3) var<uniform> pointerRect:vec4f;
@vertex fn pointer_vs(@builtin(vertex_index) i:u32)->Vertex{
    let uv=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(1,0),vec2f(1,1),vec2f(0,1))[i];
    let p=pointerRect.xy+uv*pointerRect.zw;
    return Vertex(vec4f(p*vec2f(2,-2)+vec2f(-1,1),0,1),uv);
}

// Catmull-Rom reconstruction with a local clamp to limit ringing around text.
fn cubicWeights(t:f32)->vec4f{
    let t2=t*t;
    let t3=t2*t;
    return vec4f(-t+2*t2-t3,2-5*t2+3*t3,t+4*t2-3*t3,t3-t2)*0.5;
}
@fragment fn bicubic(v:Vertex)->@location(0) vec4f{
    let size=vec2f(textureDimensions(src));
    let invSize=1.0/size;
    let p=v.uv*size-0.5;
    let base=floor(p)-0.5;
    let f=p-floor(p);
    let wx=cubicWeights(f.x);
    let wy=cubicWeights(f.y);
    var sum=vec3f(0);
    var lo=vec3f(1);
    var hi=vec3f(0);
    for(var j=0;j<4;j++){
        let y=(base.y+f32(j))*invSize.y;
        var row=vec3f(0);
        for(var i=0;i<4;i++){
            let c=sampleAt(vec2f((base.x+f32(i))*invSize.x,y));
            row+=wx[i]*c;
            if(i>0 && i<3 && j>0 && j<3){lo=min(lo,c);hi=max(hi,c);}
        }
        sum+=wy[j]*row;
    }
    return vec4f(clamp(sum,lo,hi),1);
}
