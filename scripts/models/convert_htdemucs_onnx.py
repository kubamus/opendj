#!/usr/bin/env python3
"""Builds the ONNX version of HTDemucs 4-stem from openDJ's safetensors file.

    pip install numpy safetensors onnx
    python3 convert_htdemucs_onnx.py htdemucs.safetensors htdemucs.onnx

The same network as `convert_htdemucs_coreml.py` (whose `Net` it reuses), with
the same inputs and outputs, written as an ONNX graph instead of Core ML, for
ONNX runtimes on Windows and Linux. As there, only the network is in the
model: the spectrograms and normalizing stay in Rust in fp32.

    inputs   freq      [1, 4, 2048, 336]   normalized CaC spectrogram
             time      [1, 2, 343980]      normalized waveform
    outputs  freq_out  [1, 16, 2048, 336]  4 stems x CaC, before denormalizing
             time_out  [1, 8, 343980]      4 stems x stereo

Weights are fp32. Opset 17, using only common operators, so ONNX Runtime and
rten both run it.

With `--split`, the weights (fp16 in the safetensors file, so nothing is
lost) go to `htdemucs.f16` beside the graph instead, half the download: the
graph's large initializers then point at an external file `htdemucs.data` (fp32),
which openDJ makes in memory by widening `htdemucs.f16` (raw little-endian
fp16, in the order and at half the offsets the graph gives). Constants that
fp16 can't hold exactly (the position tables) stay in the graph.

`--check DIR` runs the model with onnxruntime on the inputs and outputs that
`the_network_matches_its_dump` in crates/separation wrote to DIR, and prints
how close it gets to burn.
"""
import argparse
import math
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from convert_htdemucs_coreml import BINS, EPS, FRAMES, SEGMENT, STEMS, Net, weights  # noqa: E402


class T:
    """A tensor in the graph being built: its name and static shape."""

    def __init__(self, name, shape):
        self.name = name
        self.shape = tuple(int(d) for d in shape)


class Onnx:
    """Adds each op to an ONNX graph, keeping track of static shapes."""

    def __init__(self):
        from onnx import helper, numpy_helper

        self.helper = helper
        self.numpy_helper = numpy_helper
        self.nodes = []
        self.inits = []
        self.count = 0
        self.consts = {}

    def _name(self, base):
        self.count += 1
        return f"{base}_{self.count}"

    def _node(self, op, inputs, shape, **attrs):
        out = self._name(op.lower())
        self.nodes.append(self.helper.make_node(op, [self._t(i).name for i in inputs], [out], **attrs))
        return T(out, shape)

    def _t(self, x):
        """A graph tensor for x, making numpy arrays (and scalars) initializers."""
        if isinstance(x, T):
            return x
        a = np.asarray(x, dtype=np.float32)
        key = (a.shape, a.tobytes()) if a.size <= 16 else id(x)
        if key in self.consts:
            return self.consts[key]
        name = self._name("const")
        self.inits.append(self.numpy_helper.from_array(a, name))
        t = T(name, a.shape)
        if a.size <= 16:
            self.consts[key] = t
        return t

    def _ints(self, values):
        name = self._name("ints")
        self.inits.append(self.numpy_helper.from_array(np.asarray(values, dtype=np.int64), name))
        return T(name, (len(values),))

    def const(self, a):
        return np.asarray(a, dtype=np.float32)

    def shape(self, x):
        return self._t(x).shape if isinstance(x, T) else tuple(np.shape(x))

    def _bin(self, op, x, y):
        shape = np.broadcast_shapes(self.shape(x), self.shape(y))
        return self._node(op, [x, y], shape)

    def add(self, x, y):
        return self._bin("Add", x, y)

    def mul(self, x, y):
        return self._bin("Mul", x, y)

    def sigmoid(self, x):
        return self._node("Sigmoid", [x], x.shape)

    def gelu(self, x):
        # Exact GELU from Erf (the Gelu operator is opset 20).
        e = self._node("Erf", [self.mul(x, np.float32(1.0 / math.sqrt(2.0)))], x.shape)
        return self.mul(self.mul(x, np.float32(0.5)), self.add(e, np.float32(1.0)))

    def reshape(self, x, shape):
        shape = list(shape)
        assert int(np.prod(shape)) == int(np.prod(x.shape)), (x.shape, shape)
        return self._node("Reshape", [x, self._ints(shape)], shape)

    def transpose(self, x, perm):
        return self._node("Transpose", [x], [x.shape[p] for p in perm], perm=list(perm))

    def slice(self, x, begin, end):
        axes = list(range(len(begin)))
        shape = [e - b for b, e in zip(begin, end)]
        return self._node("Slice", [x, self._ints(begin), self._ints(end), self._ints(axes)], shape)

    def layer_norm(self, x, axes, gamma=None, beta=None):
        nd = len(x.shape)
        axes = sorted(a % nd for a in axes)
        if axes == list(range(axes[0], nd)) and gamma is not None:
            return self._node("LayerNormalization", [x, gamma, beta], x.shape, axis=axes[0], epsilon=EPS)
        kept = [1 if i in axes else d for i, d in enumerate(x.shape)]
        m = self._node("ReduceMean", [x], kept, axes=axes, keepdims=1)
        c = self._bin("Sub", x, m)
        v = self._node("ReduceMean", [self.mul(c, c)], kept, axes=axes, keepdims=1)
        s = self._node("Sqrt", [self.add(v, np.float32(EPS))], kept)
        y = self._bin("Div", c, s)
        if gamma is not None:
            y = self.add(self.mul(y, gamma), beta)
        return y

    def conv(self, x, w, b, strides, pad, dilations=None):
        nd = len(strides)
        dil = list(dilations or [1] * nd)
        pads = [pad[2 * i] for i in range(nd)] + [pad[2 * i + 1] for i in range(nd)]
        ks = w.shape[2:]
        size = [
            (x.shape[2 + i] + pads[i] + pads[nd + i] - dil[i] * (ks[i] - 1) - 1) // strides[i] + 1
            for i in range(nd)
        ]
        return self._node(
            "Conv", [x, w, b], [x.shape[0], w.shape[0], *size],
            strides=list(strides), pads=pads, dilations=dil, kernel_shape=list(ks),
        )

    def conv_tr(self, x, w, b, strides):
        nd = len(strides)
        ks = w.shape[2:]
        size = [(x.shape[2 + i] - 1) * strides[i] + ks[i] for i in range(nd)]
        return self._node(
            "ConvTranspose", [x, w, b], [x.shape[0], w.shape[1], *size],
            strides=list(strides), kernel_shape=list(ks),
        )

    def linear(self, x, w, b):
        y = self._node("MatMul", [x, np.ascontiguousarray(w.T)], [*x.shape[:-1], w.shape[0]])
        return self.add(y, b)

    def matmul(self, a, b, transpose_y=False):
        if transpose_y:
            perm = list(range(len(b.shape)))
            perm[-1], perm[-2] = perm[-2], perm[-1]
            b = self.transpose(b, perm)
        return self._node("MatMul", [a, b], [*a.shape[:-1], b.shape[-1]])

    def softmax(self, x, axis):
        return self._node("Softmax", [x], x.shape, axis=axis)


def build(w):
    import onnx
    from onnx import TensorProto, helper

    ops = Onnx()
    freq = T("freq", (1, 4, BINS, FRAMES))
    time = T("time", (1, 2, SEGMENT))
    f, t = Net(w, ops).forward(freq, time)
    ops.nodes.append(helper.make_node("Identity", [f.name], ["freq_out"]))
    ops.nodes.append(helper.make_node("Identity", [t.name], ["time_out"]))
    graph = helper.make_graph(
        ops.nodes,
        "htdemucs",
        [
            helper.make_tensor_value_info("freq", TensorProto.FLOAT, list(freq.shape)),
            helper.make_tensor_value_info("time", TensorProto.FLOAT, list(time.shape)),
        ],
        [
            helper.make_tensor_value_info("freq_out", TensorProto.FLOAT, [1, STEMS * 4, BINS, FRAMES]),
            helper.make_tensor_value_info("time_out", TensorProto.FLOAT, [1, STEMS * 2, SEGMENT]),
        ],
        ops.inits,
    )
    model = helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)], producer_name="openDJ")
    model.doc_string = "HTDemucs 4-stem network (Meta) for openDJ's high-quality stems; stems drums,bass,other,vocals"
    onnx.checker.check_model(model)
    return model


EXTERNAL = "htdemucs.data"


def split(model, weights_out):
    """Moves every large fp16-exact initializer to weights_out as fp16."""
    from onnx import numpy_helper

    offset = 0
    with open(weights_out, "wb") as f:
        for init in model.graph.initializer:
            a = numpy_helper.to_array(init)
            if a.dtype != np.float32 or a.size < 1024:
                continue
            h = a.astype("<f2")
            if not np.array_equal(h.astype(np.float32), a):
                continue
            f.write(h.tobytes())
            length = a.size * 4
            init.ClearField("raw_data")
            init.ClearField("float_data")
            init.data_location = init.EXTERNAL
            for k, v in [("location", EXTERNAL), ("offset", str(offset)), ("length", str(length))]:
                e = init.external_data.add()
                e.key, e.value = k, v
            offset += length
    print(f"{weights_out}: {offset // 2} bytes of fp16 weights")


def widen(weights_in, folder):
    """Writes folder/htdemucs.data from the fp16 file, as openDJ does in memory."""
    np.fromfile(weights_in, dtype="<f2").astype("<f4").tofile(os.path.join(folder, EXTERNAL))


def check(path, folder):
    import onnxruntime as ort

    read = lambda name, shape: np.fromfile(f"{folder}/{name}.f32", dtype="<f4").reshape(shape)
    weights16 = os.path.join(os.path.dirname(os.path.abspath(path)), "htdemucs.f16")
    if os.path.exists(weights16):
        widen(weights16, os.path.dirname(os.path.abspath(path)))
    sess = ort.InferenceSession(path, providers=["CPUExecutionProvider"])
    feeds = {"freq": read("freq", (1, 4, BINS, FRAMES)), "time": read("time", (1, 2, SEGMENT))}
    f, t = sess.run(["freq_out", "time_out"], feeds)
    for name, got in [("freq_out", f), ("time_out", t)]:
        want = read(name, got.shape)
        snr = 10 * math.log10((want.astype(np.float64) ** 2).sum() / max(((want - got).astype(np.float64) ** 2).sum(), 1e-30))
        print(f"{name}: {snr:.1f} dB against burn")
        assert snr > 60, name


if __name__ == "__main__":
    a = argparse.ArgumentParser()
    a.add_argument("weights")
    a.add_argument("out")
    a.add_argument("--check")
    a.add_argument("--split", action="store_true", help="weights to htdemucs.f16 beside the graph")
    args = a.parse_args()
    if args.check:
        check(args.out, args.check)
    else:
        import onnx

        model = build(weights(args.weights))
        if args.split:
            split(model, os.path.join(os.path.dirname(os.path.abspath(args.out)), "htdemucs.f16"))
        onnx.save(model, args.out)
        print(f"{args.out}: saved")
