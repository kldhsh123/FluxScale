// WGSL adaptation of AMD FidelityFX FSR 1. See LICENSE-Scaling.txt.
@fragment fn easu(v:Vertex)->@location(0) vec4f {
    let size=vec2f(textureDimensions(src));
    let pos=v.uv*size-0.5;
    let f=fract(pos);
    var rgb:array<vec3f,16>;
    var y:array<f32,16>;
    for(var i=0;i<16;i++){
        if (i==0 || i==3 || i==12 || i==15){continue;}
        let q=vec2f(f32(i%4),f32(i/4))-1.0;
        rgb[i]=sampleAt((floor(pos)+q+0.5)/size);
        y[i]=dot(rgb[i],vec3f(0.5,1,0.5));
    }
    var dir=vec2f(0);
    var len=0.0;
    var lo=vec3f(1);
    var hi=vec3f(0);
    for(var k=0;k<4;k++){
        let i=5+k%2+4*(k/2);
        let w=1.0-abs(f-vec2f(f32(k%2),f32(k/2)));
        let a=vec2f(y[i-1],y[i-4]);
        let b=vec2f(y[i+1],y[i+4]);
        let r=saturate(abs(b-a)/max(vec2f(0.000001),max(abs(b-y[i]),abs(a-y[i]))));
        dir+=(b-a)*w.x*w.y;
        len+=dot(r,r)*w.x*w.y;
        lo=min(lo,rgb[i]);
        hi=max(hi,rgb[i]);
    }
    if(dot(dir,dir)<1.0/32768.0){dir=vec2f(1,0);}else{dir=normalize(dir);}
    len=len*len*0.25;
    let stretch=1.0/max(abs(dir.x),abs(dir.y));
    let scale=vec2f(1.0+(stretch-1.0)*len,1.0-0.5*len);
    let lob=0.5-0.29*len;
    var accum=vec4f(0);
    for(var i=0;i<16;i++){
        if(i==0 || i==3 || i==12 || i==15){continue;}
        let off=vec2f(f32(i%4),f32(i/4))-1.0-f;
        let q=vec2f(dot(off,dir),dot(off,vec2f(-dir.y,dir.x)))*scale;
        let d=min(dot(q,q),1.0/lob);
        let a=lob*d-1.0;
        let b=0.4*d-1.0;
        accum+=vec4f(rgb[i],1)*((1.5625*b*b-0.5625)*a*a);
    }
    return vec4f(clamp(accum.rgb/accum.w,lo,hi),1);
}
@fragment fn rcas(v:Vertex)->@location(0) vec4f {
    let step=1.0/vec2f(textureDimensions(src));
    let x=vec2f(step.x,0);
    let y=vec2f(0,step.y);
    let c=sampleAt(v.uv);
    let a=sampleAt(v.uv-x);
    let b=sampleAt(v.uv+x);
    let d=sampleAt(v.uv-y);
    let e=sampleAt(v.uv+y);
    let lo=min(min(a,b),min(d,e));
    let hi=max(max(a,b),max(d,e));
    let eps=vec3f(0.000001);
    let bound=max(-min(lo,c)/max(4.0*hi,eps),(max(hi,c)-1.0)/max(4.0*(1.0-lo),eps));
    let lobe=clamp(max(bound.x,max(bound.y,bound.z)),-0.1875,0.0)*saturate(strength/1.5);
    return vec4f((c+lobe*(a+b+d+e))/(1.0+4.0*lobe),1);
}
