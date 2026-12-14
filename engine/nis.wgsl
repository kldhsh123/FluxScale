// NVIDIA Image Scaling SDK 1.0.3 SDR port. See LICENSE-Scaling.txt.
@group(0) @binding(2) var<uniform> coeff:array<vec4f,256>;
fn tap(k:i32,i:i32)->f32{return coeff[k*2+i/4][i%4];}
alias Patch=array<array<f32,6>,6>;
fn edge(p:Patch,i:i32,j:i32)->vec4f {
    let a=p[i-1][j-1];let b=p[i-1][j];let c=p[i-1][j+1];
    let d=p[i][j-1];let e=p[i][j+1];
    let g=p[i+1][j-1];let h=p[i+1][j];let k=p[i+1][j+1];
    let grad=abs(vec4f(a+b+c-g-h-k,a+d+g-c-e-k,d+a+b-h-k-e,d+g+h-b-c-e));
    let hi=max(grad.xz,grad.yw);
    let lo=min(grad.xz,grad.yw);
    let axis=hi.x>max(max(lo.x*2.201171875,lo.y),0.0625);
    let diag=hi.y>max(max(lo.y*2.201171875,lo.x),0.0625);
    let weights=select(vec2f(1),hi/max(hi.x+hi.y,0.000001),axis && diag);
    return select(vec4f(0),weights.xxyy,vec4<bool>(axis && grad.x>=grad.y,axis && grad.y>grad.x,diag && grad.z>=grad.w,diag && grad.w>grad.z));
}
fn phase(t:f32)->i32{return clamp(i32(t*64.0),0,63);}
fn contrast(a:f32,b:f32,c:f32)->f32{return max(max(a,b),c)-min(min(a,b),c);}
fn poly(p:array<f32,6>,f:f32)->f32{
    let k=phase(f);
    var y=0.0;var usm=0.0;
    for(var i=0;i<6;i++){
        y+=p[i]*tap(k,i);
        usm+=p[i]*tap(64+k,i);
    }
    let a=contrast(p[1],p[2],select(p[3],p[0],k<=32));
    let b=contrast(p[3],p[4],select(p[5],p[2],k<=32));
    let lti=1.0-saturate((max(a,b)/(min(a,b)+1.0/255.0)-2.0)/8.0);
    let t=strength/1.5-0.5;
    let m=t*select(1.0,1.25,t>=0.0);
    let n=t*select(1.75,1.25,t>=0.0);
    let dark=1.0-saturate((y-0.45)/0.45);
    let gain=mix(max(0.0,0.4+m*1.2),1.6+n*1.8,dark);
    let limit=max(0.0,y)*mix(max(0.1,0.14+m*0.32),0.5+m*0.6,dark);
    return y+clamp(usm*gain,-limit,limit)*lti;
}
fn diagonal(p:Patch,f:vec2f,reverse:bool)->f32{
    // Mirroring Y turns the 135 degree filter into the 45 degree case.
    let sy=select(1,-1,reverse);
    let row=select(0,5,reverse);
    let fy=select(f.y,1.0-f.y,reverse);
    let t=(f.x-fy)*0.5;
    let signX=select(-1,1,t>=0.0);
    var temp:array<f32,7>;
    for(var i=1;i<=4;i++){
        temp[2*i-2]=mix(p[row+i*sy][i],p[row+(i-signX)*sy][i+signX],abs(t));
        if(i<4){temp[2*i-1]=mix(p[row+(i+1)*sy][i],p[row+i*sy][i+1],0.5+t);}
    }
    let u=f.x+fy;
    var taps:array<f32,6>;
    for(var i=0;i<6;i++){taps[i]=temp[i+select(0,1,u>=1.0)];}
    return poly(taps,fract(u));
}
@fragment fn nis(v:Vertex)->@location(0) vec4f{
    let size=vec2f(textureDimensions(src));
    let pos=v.uv*size-0.5;
    let f=fract(pos);
    let luma=vec3f(0.2126,0.7152,0.0722);
    var p:Patch;
    var base=0.0;
    for(var i=0;i<6;i++){
        for(var j=0;j<6;j++){
            let q=(floor(pos)+vec2f(f32(j),f32(i))-1.5)/size;
            let y=dot(sampleAt(q),luma);
            p[i][j]=y;
            base+=y*tap(phase(f.x),j)*tap(phase(f.y),i);
        }
    }
    let w=mix(mix(edge(p,2,2),edge(p,2,3),f.x),mix(edge(p,3,2),edge(p,3,3),f.x),f.y);
    var result=base*(1.0-dot(w,vec4f(1)));
    var taps:array<f32,6>;
    if(w.x>0.0){
        for(var i=0;i<6;i++){taps[i]=mix(p[i][2],p[i][3],f.x);}
        result+=w.x*poly(taps,f.y);
    }
    if(w.y>0.0){
        for(var i=0;i<6;i++){taps[i]=mix(p[2][i],p[3][i],f.y);}
        result+=w.y*poly(taps,f.x);
    }
    if(w.z>0.0){result+=w.z*diagonal(p,f,false);}
    if(w.w>0.0){result+=w.w*diagonal(p,f,true);}
    let rgb=sampleAt(v.uv);
    return vec4f(saturate(rgb+(result-dot(rgb,luma))),1);
}
