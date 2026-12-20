// Pure core WGSL 1.0 compute shaders for Practical-RIFE v4.22-lite (MIT).
// Uses pack2x16float / unpack2x16float so every DX12 and Vulkan GPU is supported without f16 extension.

pub(super) const TEX_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var src_tex: texture_2d<f32>;
@group(0) @binding(2) var src_sampler: sampler;
@group(0) @binding(3) var<storage, read_write> dst: array<vec2<u32>>;

fn pack4(v: vec4<f32>) -> vec2<u32> {
    return vec2<u32>(pack2x16float(v.xy), pack2x16float(v.zw));
}

@compute @workgroup_size(8, 8, 1)
fn tex_to_tensor(@builtin(global_invocation_id) gid: vec3<u32>) {
    if gid.x >= p.out_w || gid.y >= p.out_h {
        return;
    }
    let uv = (vec2<f32>(f32(gid.x), f32(gid.y)) + 0.5) / vec2<f32>(f32(p.out_w), f32(p.out_h));
    let c = textureSampleLevel(src_tex, src_sampler, uv, 0.0);
    dst[gid.y * p.out_w + gid.x] = pack4(vec4<f32>(c.rgb, 0.0));
}
"#;

pub(super) const DIFF_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> a_buf: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> b_buf: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> diff_out: array<u32>;

var<workgroup> shared_sum: array<f32, 256>;

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

@compute @workgroup_size(16, 16, 1)
fn frame_diff(
    @builtin(local_invocation_id) lid: vec3<u32>,
    @builtin(local_invocation_index) lidx: u32,
) {
    let x = min((lid.x * p.in_w + p.in_w / 2u) / 16u, p.in_w - 1u);
    let y = min((lid.y * p.in_h + p.in_h / 2u) / 16u, p.in_h - 1u);
    let idx = y * p.in_w + x;
    let a = unpack4(a_buf[idx]).rgb;
    let b = unpack4(b_buf[idx]).rgb;
    let d = abs(a - b);
    shared_sum[lidx] = (d.r + d.g + d.b) * (1.0 / 3.0);
    workgroupBarrier();
    var stride = 128u;
    loop {
        if lidx < stride {
            shared_sum[lidx] += shared_sum[lidx + stride];
        }
        workgroupBarrier();
        if stride <= 1u {
            break;
        }
        stride = stride >> 1u;
    }
    if lidx == 0u {
        let mad = shared_sum[0] * (1.0 / 256.0);
        diff_out[0] = u32(clamp(mad * 1000000.0, 0.0, 1000000.0));
    }
}
"#;

pub(super) const CONV_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> w_buf: array<u32>;
@group(0) @binding(2) var<storage, read> in_buf: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> out_buf: array<vec2<u32>>;

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

fn pack4(v: vec4<f32>) -> vec2<u32> {
    return vec2<u32>(pack2x16float(v.xy), pack2x16float(v.zw));
}

fn load_bias(b_off: u32, og: u32) -> vec4<f32> {
    let b = b_off + og * 4u;
    return vec4<f32>(
        bitcast<f32>(w_buf[b]),
        bitcast<f32>(w_buf[b + 1u]),
        bitcast<f32>(w_buf[b + 2u]),
        bitcast<f32>(w_buf[b + 3u]),
    );
}

fn lrelu(v: vec4<f32>) -> vec4<f32> {
    return select(v * 0.2, v, v > vec4<f32>(0.0));
}

@compute @workgroup_size(8, 8, 1)
fn conv3x3_s1(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox0 = gid.x * 2u;
    let oy = gid.y;
    let og = gid.z;
    if ox0 >= p.out_w || oy >= p.out_h || og >= p.out_g4 {
        return;
    }
    let ox1 = ox0 + 1u;
    let has_x1 = ox1 < p.out_w;
    var acc0 = load_bias(p.b_off, og);
    var acc1 = acc0;
    let in_w = p.in_w;
    let in_h = p.in_h;
    let in_g4 = p.in_g4;
    let og_base = p.w_off + og * 9u * in_g4 * 8u;

    for (var ky = 0u; ky < 3u; ky++) {
        let iy = i32(oy) + i32(ky) - 1;
        if iy < 0 || iy >= i32(in_h) {
            continue;
        }
        let row_base = u32(iy) * in_w;
        for (var kx = 0u; kx < 3u; kx++) {
            let ix0 = i32(ox0) + i32(kx) - 1;
            let ix1 = ix0 + 1;
            let ok0 = ix0 >= 0 && ix0 < i32(in_w);
            let ok1 = has_x1 && ix1 >= 0 && ix1 < i32(in_w);
            if !ok0 && !ok1 {
                continue;
            }
            let w_kbase = og_base + (ky * 3u + kx) * in_g4 * 8u;
            let p0_base = (row_base + u32(max(ix0, 0))) * in_g4;
            let p1_base = (row_base + u32(max(ix1, 0))) * in_g4;
            for (var ig = 0u; ig < in_g4; ig++) {
                let wp = w_kbase + ig * 8u;
                let w0 = vec4<f32>(unpack2x16float(w_buf[wp]), unpack2x16float(w_buf[wp + 1u]));
                let w1 = vec4<f32>(unpack2x16float(w_buf[wp + 2u]), unpack2x16float(w_buf[wp + 3u]));
                let w2 = vec4<f32>(unpack2x16float(w_buf[wp + 4u]), unpack2x16float(w_buf[wp + 5u]));
                let w3 = vec4<f32>(unpack2x16float(w_buf[wp + 6u]), unpack2x16float(w_buf[wp + 7u]));
                if ok0 {
                    let v0 = unpack4(in_buf[p0_base + ig]);
                    acc0 += vec4<f32>(dot(w0, v0), dot(w1, v0), dot(w2, v0), dot(w3, v0));
                }
                if ok1 {
                    let v1 = unpack4(in_buf[p1_base + ig]);
                    acc1 += vec4<f32>(dot(w0, v1), dot(w1, v1), dot(w2, v1), dot(w3, v1));
                }
            }
        }
    }
    if (p.flags & 2u) != 0u {
        acc0 += unpack4(in_buf[(oy * in_w + ox0) * in_g4 + og]);
        if has_x1 {
            acc1 += unpack4(in_buf[(oy * in_w + ox1) * in_g4 + og]);
        }
    }
    if (p.flags & 1u) != 0u {
        acc0 = lrelu(acc0);
        acc1 = lrelu(acc1);
    }
    let out_row = oy * p.out_w;
    out_buf[(out_row + ox0) * p.out_g4 + og] = pack4(acc0);
    if has_x1 {
        out_buf[(out_row + ox1) * p.out_g4 + og] = pack4(acc1);
    }
}

@compute @workgroup_size(8, 8, 1)
fn conv3x3_s2(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    let og = gid.z;
    if ox >= p.out_w || oy >= p.out_h || og >= p.out_g4 {
        return;
    }
    var acc = load_bias(p.b_off, og);
    let in_w = p.in_w;
    let in_h = p.in_h;
    let in_g4 = p.in_g4;
    let og_base = p.w_off + og * 9u * in_g4 * 8u;

    for (var ky = 0u; ky < 3u; ky++) {
        let iy = i32(oy * 2u) + i32(ky) - 1;
        if iy < 0 || iy >= i32(in_h) {
            continue;
        }
        let row_base = u32(iy) * in_w;
        for (var kx = 0u; kx < 3u; kx++) {
            let ix = i32(ox * 2u) + i32(kx) - 1;
            if ix < 0 || ix >= i32(in_w) {
                continue;
            }
            let w_kbase = og_base + (ky * 3u + kx) * in_g4 * 8u;
            let p_base = (row_base + u32(ix)) * in_g4;
            for (var ig = 0u; ig < in_g4; ig++) {
                let wp = w_kbase + ig * 8u;
                let w0 = vec4<f32>(unpack2x16float(w_buf[wp]), unpack2x16float(w_buf[wp + 1u]));
                let w1 = vec4<f32>(unpack2x16float(w_buf[wp + 2u]), unpack2x16float(w_buf[wp + 3u]));
                let w2 = vec4<f32>(unpack2x16float(w_buf[wp + 4u]), unpack2x16float(w_buf[wp + 5u]));
                let w3 = vec4<f32>(unpack2x16float(w_buf[wp + 6u]), unpack2x16float(w_buf[wp + 7u]));
                let v = unpack4(in_buf[p_base + ig]);
                acc += vec4<f32>(dot(w0, v), dot(w1, v), dot(w2, v), dot(w3, v));
            }
        }
    }
    if (p.flags & 1u) != 0u {
        acc = lrelu(acc);
    }
    out_buf[(oy * p.out_w + ox) * p.out_g4 + og] = pack4(acc);
}

@compute @workgroup_size(8, 8, 1)
fn deconv4x4_s2(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    let og = gid.z;
    if ox >= p.out_w || oy >= p.out_h || og >= p.out_g4 {
        return;
    }
    var acc = load_bias(p.b_off, og);
    let in_w = p.in_w;
    let in_h = p.in_h;
    let in_g4 = p.in_g4;
    let px = ox & 1u;
    let py = oy & 1u;
    let mx = ox >> 1u;
    let my = oy >> 1u;
    let og_base = p.w_off + og * 16u * in_g4 * 8u;

    for (var ty = 0u; ty < 2u; ty++) {
        let iy = i32(my + py) - 1 + i32(ty);
        if iy < 0 || iy >= i32(in_h) {
            continue;
        }
        let ky = 3u - py - ty * 2u;
        let row_base = u32(iy) * in_w;
        for (var tx = 0u; tx < 2u; tx++) {
            let ix = i32(mx + px) - 1 + i32(tx);
            if ix < 0 || ix >= i32(in_w) {
                continue;
            }
            let kx = 3u - px - tx * 2u;
            let w_kbase = og_base + (ky * 4u + kx) * in_g4 * 8u;
            let p_base = (row_base + u32(ix)) * in_g4;
            for (var ig = 0u; ig < in_g4; ig++) {
                let wp = w_kbase + ig * 8u;
                let w0 = vec4<f32>(unpack2x16float(w_buf[wp]), unpack2x16float(w_buf[wp + 1u]));
                let w1 = vec4<f32>(unpack2x16float(w_buf[wp + 2u]), unpack2x16float(w_buf[wp + 3u]));
                let w2 = vec4<f32>(unpack2x16float(w_buf[wp + 4u]), unpack2x16float(w_buf[wp + 5u]));
                let w3 = vec4<f32>(unpack2x16float(w_buf[wp + 6u]), unpack2x16float(w_buf[wp + 7u]));
                let v = unpack4(in_buf[p_base + ig]);
                acc += vec4<f32>(dot(w0, v), dot(w1, v), dot(w2, v), dot(w3, v));
            }
        }
    }
    out_buf[(oy * p.out_w + ox) * p.out_g4 + og] = pack4(acc);
}

@compute @workgroup_size(8, 8, 1)
fn deconv4x4_ps2(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    let og = gid.z;
    if ox >= p.out_w || oy >= p.out_h || og >= 4u {
        return;
    }
    let sub = (oy & 1u) * 2u + (ox & 1u);
    let dx = ox >> 1u;
    let dy = oy >> 1u;
    let px = dx & 1u;
    let py = dy & 1u;
    let mx = dx >> 1u;
    let my = dy >> 1u;
    let in_w = p.in_w;
    let in_h = p.in_h;
    let in_g4 = p.in_g4;
    let sub_w_stride = 4u * 16u * in_g4 * 8u;
    let og_base = p.w_off + sub * sub_w_stride + og * 16u * in_g4 * 8u;
    var acc = load_bias(p.b_off + sub * 16u, og);

    for (var ty = 0u; ty < 2u; ty++) {
        let iy = i32(my + py) - 1 + i32(ty);
        if iy < 0 || iy >= i32(in_h) {
            continue;
        }
        let ky = 3u - py - ty * 2u;
        let row_base = u32(iy) * in_w;
        for (var tx = 0u; tx < 2u; tx++) {
            let ix = i32(mx + px) - 1 + i32(tx);
            if ix < 0 || ix >= i32(in_w) {
                continue;
            }
            let kx = 3u - px - tx * 2u;
            let w_kbase = og_base + (ky * 4u + kx) * in_g4 * 8u;
            let p_base = (row_base + u32(ix)) * in_g4;
            for (var ig = 0u; ig < in_g4; ig++) {
                let wp = w_kbase + ig * 8u;
                let w0 = vec4<f32>(unpack2x16float(w_buf[wp]), unpack2x16float(w_buf[wp + 1u]));
                let w1 = vec4<f32>(unpack2x16float(w_buf[wp + 2u]), unpack2x16float(w_buf[wp + 3u]));
                let w2 = vec4<f32>(unpack2x16float(w_buf[wp + 4u]), unpack2x16float(w_buf[wp + 5u]));
                let w3 = vec4<f32>(unpack2x16float(w_buf[wp + 6u]), unpack2x16float(w_buf[wp + 7u]));
                let v = unpack4(in_buf[p_base + ig]);
                acc += vec4<f32>(dot(w0, v), dot(w1, v), dot(w2, v), dot(w3, v));
            }
        }
    }
    out_buf[(oy * p.out_w + ox) * 4u + og] = pack4(acc);
}
"#;

pub(super) const PACK_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> img0_buf: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read> img1_buf: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read> f0_buf: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read> f1_buf: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> flow_in: array<vec2<u32>>;
@group(0) @binding(6) var<storage, read> mf_in: array<vec2<u32>>;
@group(0) @binding(7) var<storage, read_write> blk_in: array<vec2<u32>>;

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

fn pack4(v: vec4<f32>) -> vec2<u32> {
    return vec2<u32>(pack2x16float(v.xy), pack2x16float(v.zw));
}

fn sample_img0(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(img0_buf[y0 * w + x0]), unpack4(img0_buf[y0 * w + x1]), fx),
        mix(unpack4(img0_buf[y1 * w + x0]), unpack4(img0_buf[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_img1(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(img1_buf[y0 * w + x0]), unpack4(img1_buf[y0 * w + x1]), fx),
        mix(unpack4(img1_buf[y1 * w + x0]), unpack4(img1_buf[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_f0(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(f0_buf[y0 * w + x0]), unpack4(f0_buf[y0 * w + x1]), fx),
        mix(unpack4(f0_buf[y1 * w + x0]), unpack4(f0_buf[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_f1(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(f1_buf[y0 * w + x0]), unpack4(f1_buf[y0 * w + x1]), fx),
        mix(unpack4(f1_buf[y1 * w + x0]), unpack4(f1_buf[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_flow(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(flow_in[y0 * w + x0]), unpack4(flow_in[y0 * w + x1]), fx),
        mix(unpack4(flow_in[y1 * w + x0]), unpack4(flow_in[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_mf(g: u32, sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(mf_in[(y0 * w + x0) * 3u + g]), unpack4(mf_in[(y0 * w + x1) * 3u + g]), fx),
        mix(unpack4(mf_in[(y1 * w + x0) * 3u + g]), unpack4(mf_in[(y1 * w + x1) * 3u + g]), fx),
        fy,
    );
}

@compute @workgroup_size(8, 8, 1)
fn pack_block0_in(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if ox >= p.out_w || oy >= p.out_h {
        return;
    }
    let sx = (f32(ox) + 0.5) * f32(p.in_w) / f32(p.out_w) - 0.5;
    let sy = (f32(oy) + 0.5) * f32(p.in_h) / f32(p.out_h) - 0.5;
    let i0 = sample_img0(sx, sy);
    let i1 = sample_img1(sx, sy);
    let f0 = sample_f0(sx, sy);
    let f1 = sample_f1(sx, sy);
    let base = (oy * p.out_w + ox) * 4u;
    blk_in[base + 0u] = pack4(vec4<f32>(i0.r, i0.g, i0.b, i1.r));
    blk_in[base + 1u] = pack4(vec4<f32>(i1.g, i1.b, f0.x, f0.y));
    blk_in[base + 2u] = pack4(vec4<f32>(f0.z, f0.w, f1.x, f1.y));
    blk_in[base + 3u] = pack4(vec4<f32>(f1.z, f1.w, p.timestep, 0.0));
}

@compute @workgroup_size(8, 8, 1)
fn pack_blockn_in(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if ox >= p.out_w || oy >= p.out_h {
        return;
    }
    let sx = clamp((f32(ox) + 0.5) * f32(p.in_w) / f32(p.out_w) - 0.5, 0.0, f32(p.in_w - 1u));
    let sy = clamp((f32(oy) + 0.5) * f32(p.in_h) / f32(p.out_h) - 0.5, 0.0, f32(p.in_h - 1u));
    let fl = sample_flow(sx, sy);
    let mf0 = sample_mf(0u, sx, sy);
    let mf1 = sample_mf(1u, sx, sy);
    let mf2 = sample_mf(2u, sx, sy);
    let w0x = sx + fl.x;
    let w0y = sy + fl.y;
    let w1x = sx + fl.z;
    let w1y = sy + fl.w;
    let wi0 = sample_img0(w0x, w0y);
    let wi1 = sample_img1(w1x, w1y);
    let wf0 = sample_f0(w0x, w0y);
    let wf1 = sample_f1(w1x, w1y);
    let fl_s = fl / p.scale;
    let base = (oy * p.out_w + ox) * 7u;
    blk_in[base + 0u] = pack4(vec4<f32>(wi0.r, wi0.g, wi0.b, wi1.r));
    blk_in[base + 1u] = pack4(vec4<f32>(wi1.g, wi1.b, wf0.x, wf0.y));
    blk_in[base + 2u] = pack4(vec4<f32>(wf0.z, wf0.w, wf1.x, wf1.y));
    blk_in[base + 3u] = pack4(vec4<f32>(wf1.z, wf1.w, p.timestep, mf0.x));
    blk_in[base + 4u] = pack4(vec4<f32>(mf0.y, mf0.z, mf0.w, mf1.x));
    blk_in[base + 5u] = pack4(vec4<f32>(mf1.y, mf1.z, mf1.w, mf2.x));
    blk_in[base + 6u] = pack4(fl_s);
}
"#;

pub(super) const UNPACK_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> tmp_in: array<vec2<u32>>;
@group(0) @binding(2) var<storage, read_write> flow_rw: array<vec2<u32>>;
@group(0) @binding(3) var<storage, read_write> mf_rw: array<vec2<u32>>;

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

fn pack4(v: vec4<f32>) -> vec2<u32> {
    return vec2<u32>(pack2x16float(v.xy), pack2x16float(v.zw));
}

fn sample_tmp(g: u32, sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(tmp_in[(y0 * w + x0) * 4u + g]), unpack4(tmp_in[(y0 * w + x1) * 4u + g]), fx),
        mix(unpack4(tmp_in[(y1 * w + x0) * 4u + g]), unpack4(tmp_in[(y1 * w + x1) * 4u + g]), fx),
        fy,
    );
}

@compute @workgroup_size(8, 8, 1)
fn unpack_block_out(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if ox >= p.out_w || oy >= p.out_h {
        return;
    }
    let sx = (f32(ox) + 0.5) * f32(p.in_w) / f32(p.out_w) - 0.5;
    let sy = (f32(oy) + 0.5) * f32(p.in_h) / f32(p.out_h) - 0.5;
    let t0 = sample_tmp(0u, sx, sy);
    let t1 = sample_tmp(1u, sx, sy);
    let t2 = sample_tmp(2u, sx, sy);
    let t3 = sample_tmp(3u, sx, sy);
    let idx = oy * p.out_w + ox;
    var fl = t0 * p.scale;
    if (p.flags & 1u) != 0u {
        fl += unpack4(flow_rw[idx]);
    }
    flow_rw[idx] = pack4(fl);
    let mbase = idx * 3u;
    mf_rw[mbase + 0u] = pack4(t1);
    mf_rw[mbase + 1u] = pack4(t2);
    mf_rw[mbase + 2u] = pack4(vec4<f32>(t3.x, 0.0, 0.0, 0.0));
}
"#;

pub(super) const FINAL_SHADER: &str = r#"
struct Params {
    in_w: u32,
    in_h: u32,
    out_w: u32,
    out_h: u32,
    in_g4: u32,
    out_g4: u32,
    w_off: u32,
    b_off: u32,
    flags: u32,
    scale: f32,
    timestep: f32,
    pad0: u32,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var fin_img0: texture_2d<f32>;
@group(0) @binding(2) var fin_img1: texture_2d<f32>;
@group(0) @binding(3) var fin_sampler: sampler;
@group(0) @binding(4) var<storage, read> fin_flow: array<vec2<u32>>;
@group(0) @binding(5) var<storage, read> fin_mf: array<vec2<u32>>;
@group(0) @binding(6) var fin_out: texture_storage_2d<rgba8unorm, write>;

fn unpack4(v: vec2<u32>) -> vec4<f32> {
    return vec4<f32>(unpack2x16float(v.x), unpack2x16float(v.y));
}

fn sample_flow(sx: f32, sy: f32) -> vec4<f32> {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(fin_flow[y0 * w + x0]), unpack4(fin_flow[y0 * w + x1]), fx),
        mix(unpack4(fin_flow[y1 * w + x0]), unpack4(fin_flow[y1 * w + x1]), fx),
        fy,
    );
}

fn sample_mask(sx: f32, sy: f32) -> f32 {
    let w = p.in_w;
    let h = p.in_h;
    let cx = clamp(sx, 0.0, f32(w - 1u));
    let cy = clamp(sy, 0.0, f32(h - 1u));
    let x0 = u32(floor(cx));
    let y0 = u32(floor(cy));
    let x1 = min(x0 + 1u, w - 1u);
    let y1 = min(y0 + 1u, h - 1u);
    let fx = cx - f32(x0);
    let fy = cy - f32(y0);
    return mix(
        mix(unpack4(fin_mf[(y0 * w + x0) * 3u]).x, unpack4(fin_mf[(y0 * w + x1) * 3u]).x, fx),
        mix(unpack4(fin_mf[(y1 * w + x0) * 3u]).x, unpack4(fin_mf[(y1 * w + x1) * 3u]).x, fx),
        fy,
    );
}

@compute @workgroup_size(8, 8, 1)
fn render_final(@builtin(global_invocation_id) gid: vec3<u32>) {
    let ox = gid.x;
    let oy = gid.y;
    if ox >= p.out_w || oy >= p.out_h {
        return;
    }
    let ow = f32(p.out_w);
    let oh = f32(p.out_h);
    let sx = (f32(ox) + 0.5) * f32(p.in_w) / ow - 0.5;
    let sy = (f32(oy) + 0.5) * f32(p.in_h) / oh - 0.5;
    let fl = sample_flow(sx, sy);
    let mask_logit = sample_mask(sx, sy);
    let sx_scale = ow / f32(p.in_w);
    let sy_scale = oh / f32(p.in_h);
    let u0 = (clamp(f32(ox) + fl.x * sx_scale, 0.0, ow - 1.0) + 0.5) / ow;
    let v0 = (clamp(f32(oy) + fl.y * sy_scale, 0.0, oh - 1.0) + 0.5) / oh;
    let u1 = (clamp(f32(ox) + fl.z * sx_scale, 0.0, ow - 1.0) + 0.5) / ow;
    let v1 = (clamp(f32(oy) + fl.w * sy_scale, 0.0, oh - 1.0) + 0.5) / oh;
    let w0 = textureSampleLevel(fin_img0, fin_sampler, vec2<f32>(u0, v0), 0.0).rgb;
    let w1 = textureSampleLevel(fin_img1, fin_sampler, vec2<f32>(u1, v1), 0.0).rgb;
    let m = 1.0 / (1.0 + exp(-clamp(mask_logit, -20.0, 20.0)));
    let rgb = clamp(w0 * m + w1 * (1.0 - m), vec3<f32>(0.0), vec3<f32>(1.0));
    textureStore(fin_out, vec2<u32>(ox, oy), vec4<f32>(rgb, 1.0));
}
"#;
