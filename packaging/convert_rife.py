#!/usr/bin/env python3
"""Convert Practical-RIFE v4.22-lite (MIT) flownet.pkl into FluxScale's packed FP16 weight bundle.

Usage:
    python3 packaging/convert_rife.py /path/to/RIFE_v4.22.lite.zip models/rife-v4.22-lite
"""
import hashlib
import io
import json
import math
import os
import pickle
import struct
import sys
import zipfile


class FakeStorage:
    def __init__(self, dtype, key, device, size):
        self.dtype = dtype
        self.key = key
        self.size = size


class FakeTensor:
    def __init__(self, storage, offset, shape, stride):
        self.storage = storage
        self.offset = offset
        self.shape = shape
        self.stride = stride


def rebuild_tensor_v2(storage, storage_offset, size, stride, requires_grad, backward_hooks, metadata=None):
    return FakeTensor(storage, storage_offset, tuple(size), tuple(stride))


class TorchUnpickler(pickle.Unpickler):
    def find_class(self, module, name):
        if module == "torch._utils" and name == "_rebuild_tensor_v2":
            return rebuild_tensor_v2
        if module == "collections" and name == "OrderedDict":
            from collections import OrderedDict
            return OrderedDict
        if module == "torch" and name.endswith("Storage"):
            return name
        return super().find_class(module, name)

    def persistent_load(self, saved_id):
        _, data_type, key, location, size = saved_id
        return FakeStorage(data_type, key, location, size)


def load_pytorch_state(zip_or_pkl_path):
    if zipfile.is_zipfile(zip_or_pkl_path):
        with zipfile.ZipFile(zip_or_pkl_path) as z:
            names = z.namelist()
            if any(n.endswith("data.pkl") for n in names):
                pkl_bytes = open(zip_or_pkl_path, "rb").read()
            else:
                flownet = [n for n in names if n.endswith("flownet.pkl") and "__MACOSX" not in n][0]
                pkl_bytes = z.read(flownet)
    else:
        pkl_bytes = open(zip_or_pkl_path, "rb").read()

    inner = zipfile.ZipFile(io.BytesIO(pkl_bytes))
    data_pkl = [n for n in inner.namelist() if n.endswith("data.pkl")][0]
    prefix = data_pkl[: -len("data.pkl")]
    state = TorchUnpickler(io.BytesIO(inner.read(data_pkl))).load()

    tensors = {}
    for raw_name, t in state.items():
        name = raw_name[7:] if raw_name.startswith("module.") else raw_name
        blob = inner.read(f"{prefix}data/{t.storage.key}")
        count = 1
        for d in t.shape:
            count *= d
        assert t.storage.dtype == "FloatStorage", f"Unexpected dtype {t.storage.dtype} for {name}"
        vals = struct.unpack_from(f"<{count}f", blob, t.offset * 4)
        for v in vals:
            if not math.isfinite(v):
                raise ValueError(f"Non-finite weight in {name}")
        tensors[name] = (t.shape, vals)
    return tensors


def pack_f16_list(values):
    # Pack pairs of floats as little-endian IEEE 754 binary16 (matches WGSL unpack2x16float).
    assert len(values) % 2 == 0
    return struct.pack(f"<{len(values)}e", *values)


def pack_f32_list(values):
    return struct.pack(f"<{len(values)}f", *values)


def pack_conv2d(weight_tuple, bias_tuple, beta_tuple=None):
    """Repack Conv2d (cout, cin, kh, kw) into [cout_g4][kh][kw][cin_g4][4_out][4_in] fp16."""
    (cout, cin, kh, kw), w = weight_tuple
    (b_len,), b = bias_tuple
    assert b_len == cout
    beta = beta_tuple[1] if beta_tuple is not None else None
    if beta is not None:
        assert len(beta) == cout

    cout_g4 = (cout + 3) // 4
    cin_g4 = (cin + 3) // 4
    packed_w = []
    for og in range(cout_g4):
        for ky in range(kh):
            for kx in range(kw):
                for ig in range(cin_g4):
                    for oi in range(4):
                        co = og * 4 + oi
                        scale = beta[co] if (beta is not None and co < cout) else 1.0
                        for ii in range(4):
                            ci = ig * 4 + ii
                            if co < cout and ci < cin:
                                idx = ((co * cin + ci) * kh + ky) * kw + kx
                                packed_w.append(w[idx] * scale)
                            else:
                                packed_w.append(0.0)
    packed_b = []
    for co in range(cout_g4 * 4):
        if co < cout:
            scale = beta[co] if beta is not None else 1.0
            packed_b.append(b[co] * scale)
        else:
            packed_b.append(0.0)
    return pack_f16_list(packed_w), pack_f32_list(packed_b), [cout, cin, kh, kw]


def pack_deconv2d(weight_tuple, bias_tuple):
    """Repack ConvTranspose2d (cin, cout, kh, kw) into [cout_g4][kh][kw][cin_g4][4_out][4_in] fp16."""
    (cin, cout, kh, kw), w = weight_tuple
    (b_len,), b = bias_tuple
    assert b_len == cout
    cout_g4 = (cout + 3) // 4
    cin_g4 = (cin + 3) // 4
    packed_w = []
    for og in range(cout_g4):
        for ky in range(kh):
            for kx in range(kw):
                for ig in range(cin_g4):
                    for oi in range(4):
                        co = og * 4 + oi
                        for ii in range(4):
                            ci = ig * 4 + ii
                            if co < cout and ci < cin:
                                idx = ((ci * cout + co) * kh + ky) * kw + kx
                                packed_w.append(w[idx])
                            else:
                                packed_w.append(0.0)
    packed_b = [b[co] if co < cout else 0.0 for co in range(cout_g4 * 4)]
    return pack_f16_list(packed_w), pack_f32_list(packed_b), [cin, cout, kh, kw]


def pack_deconv_ps2(weight_tuple, bias_tuple):
    """Repack ConvTranspose2d(cin, 52, 4, 4) + PixelShuffle(2) into [sub 0..4][oc_g4 0..4][ky][kx][cin_g4][4_out][4_in] fp16."""
    (cin, dc_total, kh, kw), w = weight_tuple
    (b_len,), b = bias_tuple
    assert dc_total == 52 and b_len == 52 and kh == 4 and kw == 4
    out_ch = 13
    oc_g4 = 4  # 16 padded
    cin_g4 = (cin + 3) // 4
    packed_w = []
    packed_b = []
    for sub in range(4):
        for og in range(oc_g4):
            for ky in range(kh):
                for kx in range(kw):
                    for ig in range(cin_g4):
                        for oi in range(4):
                            oc = og * 4 + oi
                            dc = oc * 4 + sub
                            for ii in range(4):
                                ci = ig * 4 + ii
                                if oc < out_ch and ci < cin:
                                    idx = ((ci * dc_total + dc) * kh + ky) * kw + kx
                                    packed_w.append(w[idx])
                                else:
                                    packed_w.append(0.0)
        for oc in range(oc_g4 * 4):
            if oc < out_ch:
                packed_b.append(b[oc * 4 + sub])
            else:
                packed_b.append(0.0)
    return pack_f16_list(packed_w), pack_f32_list(packed_b), [cin, out_ch, kh, kw]


def main():
    if len(sys.argv) != 3:
        print(f"Usage: {sys.argv[0]} <RIFE_v4.22.lite.zip|flownet.pkl> <out_dir>", file=sys.stderr)
        sys.exit(1)
    src, out_dir = sys.argv[1], sys.argv[2]
    os.makedirs(out_dir, exist_ok=True)
    tensors = load_pytorch_state(src)

    blob = bytearray()
    entries = {}

    def emit(name, w_bytes, b_bytes, shape):
        assert len(blob) % 4 == 0
        w_off = len(blob)
        blob.extend(w_bytes)
        assert len(blob) % 4 == 0
        b_off = len(blob)
        blob.extend(b_bytes)
        entries[name] = {
            "shape": shape,
            "w_offset": w_off,
            "w_bytes": len(w_bytes),
            "b_offset": b_off,
            "b_bytes": len(b_bytes),
        }

    # Head encoder
    for i in range(3):
        wb, bb, sh = pack_conv2d(tensors[f"encode.cnn{i}.weight"], tensors[f"encode.cnn{i}.bias"])
        emit(f"encode.cnn{i}", wb, bb, sh)
    wb, bb, sh = pack_deconv2d(tensors["encode.cnn3.weight"], tensors["encode.cnn3.bias"])
    emit("encode.cnn3", wb, bb, sh)

    # Detect 4-block (v4.22-lite / v4.25-lite) vs 5-block (v4.25 / v4.26) IFNet automatically.
    num_blocks = 0
    while f"block{num_blocks}.conv0.0.0.weight" in tensors:
        num_blocks += 1
    assert num_blocks in (4, 5), f"Unsupported RIFE block count: {num_blocks}"

    block_specs = []
    for b_idx in range(num_blocks):
        prefix = f"block{b_idx}"
        scale = 1 << (num_blocks - 1 - b_idx)
        c = tensors[f"{prefix}.conv0.1.0.weight"][0][0]
        block_specs.append({"channels": c, "scale": scale})
        for s in range(2):
            wb, bb, sh = pack_conv2d(
                tensors[f"{prefix}.conv0.{s}.0.weight"],
                tensors[f"{prefix}.conv0.{s}.0.bias"],
            )
            emit(f"{prefix}.conv0.{s}", wb, bb, sh)
        for r in range(8):
            wb, bb, sh = pack_conv2d(
                tensors[f"{prefix}.convblock.{r}.conv.weight"],
                tensors[f"{prefix}.convblock.{r}.conv.bias"],
                tensors[f"{prefix}.convblock.{r}.beta"],
            )
            emit(f"{prefix}.res.{r}", wb, bb, sh)
        wb, bb, sh = pack_deconv_ps2(
            tensors[f"{prefix}.lastconv.0.weight"],
            tensors[f"{prefix}.lastconv.0.bias"],
        )
        emit(f"{prefix}.lastconv", wb, bb, sh)

    weights_path = os.path.join(out_dir, "weights.bin")
    with open(weights_path, "wb") as f:
        f.write(blob)

    model_name = os.path.basename(os.path.normpath(out_dir))
    manifest = {
        "format": 1,
        "model": model_name,
        "license": "MIT",
        "blocks": block_specs,
        "layers": entries,
    }
    manifest_bytes = (json.dumps(manifest, indent=2) + "\n").encode("utf-8")
    manifest_path = os.path.join(out_dir, "manifest.json")
    with open(manifest_path, "wb") as f:
        f.write(manifest_bytes)

    w_sha = hashlib.sha256(blob).hexdigest()
    m_sha = hashlib.sha256(manifest_bytes).hexdigest()
    print(f"Wrote {weights_path}: {len(blob):,} bytes ({len(blob)/1024/1024:.2f} MiB) sha256={w_sha}")
    print(f"Wrote {manifest_path}: {len(manifest_bytes):,} bytes sha256={m_sha}")


if __name__ == "__main__":
    main()
