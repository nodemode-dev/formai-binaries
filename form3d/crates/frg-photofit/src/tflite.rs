use crate::flat::{Flat, Table};

const ADD: i32 = 0;
const CONCATENATION: i32 = 2;
const CONV_2D: i32 = 3;
const DEPTHWISE_CONV_2D: i32 = 4;
const DEQUANTIZE: i32 = 6;
const MAX_POOL_2D: i32 = 17;
const RELU: i32 = 19;
const RESHAPE: i32 = 22;
const PAD: i32 = 34;
const PRELU: i32 = 54;

const FLOAT32: u8 = 0;
const FLOAT16: u8 = 1;
const INT32: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Activation {
    None,
    Relu,
    ReluN1To1,
    Relu6,
    Tanh,
}

impl Activation {
    fn from(code: u8) -> Result<Activation, String> {
        Ok(match code {
            0 => Activation::None,
            1 => Activation::Relu,
            2 => Activation::ReluN1To1,
            3 => Activation::Relu6,
            4 => Activation::Tanh,
            other => return Err(format!("fused activation {other} is not supported")),
        })
    }

    fn apply(self, v: f32) -> f32 {
        match self {
            Activation::None => v,
            Activation::Relu => v.max(0.0),
            Activation::ReluN1To1 => v.clamp(-1.0, 1.0),
            Activation::Relu6 => v.clamp(0.0, 6.0),
            Activation::Tanh => v.tanh(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Window {
    same: bool,
    stride: [usize; 2],
    dilation: [usize; 2],
    act: Activation,
}

#[derive(Debug, Clone)]
enum Op {
    Conv { x: usize, w: usize, b: Option<usize>, out: usize, win: Window },
    Depthwise { x: usize, w: usize, b: Option<usize>, out: usize, win: Window },
    Pool { x: usize, out: usize, win: Window, filter: [usize; 2] },
    Add { a: usize, b: usize, out: usize, act: Activation },
    Pad { x: usize, pads: usize, out: usize },
    Reshape { x: usize, out: usize },
    Concat { xs: Vec<usize>, out: usize, axis: i32, act: Activation },
    Dequantize { x: usize, out: usize },
    Relu { x: usize, out: usize },
    Prelu { x: usize, alpha: usize, out: usize },
}

#[derive(Debug, Clone)]
enum Constant {
    None,
    F32(Vec<f32>),
    F16(Vec<u16>),
    I32(Vec<i32>),
}

#[derive(Debug, Clone)]
struct Tensor {
    name: String,
    shape: Vec<usize>,
    constant: Constant,
}

/// A TensorFlow Lite model read from its FlatBuffers bytes by our own reader, for the operators the MediaPipe face
/// detector and face landmark models use (2D convolution, depthwise convolution, max pooling, add, pad, reshape,
/// concatenation, ReLU, PReLU and float16 dequantization), evaluated in float32, batch 1, NHWC.
#[derive(Debug, Clone)]
pub struct Model {
    tensors: Vec<Tensor>,
    ops: Vec<Op>,
    inputs: Vec<usize>,
    outputs: Vec<usize>,
    pub version: u32,
    pub description: String,
}

fn index(i: i32, count: usize) -> Result<usize, String> {
    if i < 0 || i as usize >= count {
        return Err(format!("tensor index {i} is out of range"));
    }
    Ok(i as usize)
}

fn optional(i: Option<&i32>, count: usize) -> Result<Option<usize>, String> {
    match i {
        Some(v) if *v >= 0 => Ok(Some(index(*v, count)?)),
        _ => Ok(None),
    }
}

fn window(f: &Flat, opt: Option<Table>, depthwise: bool) -> Result<Window, String> {
    let Some(t) = opt else { return Err("a convolution has no options".into()) };
    let (act_slot, dil_w, dil_h) = if depthwise { (4, 5, 6) } else { (3, 4, 5) };
    let pos = |v: i32| v.max(1) as usize;
    Ok(Window {
        same: f.scalar_u8(t, 0, 0)? == 0,
        stride: [pos(f.scalar_i32(t, 2, 1)?), pos(f.scalar_i32(t, 1, 1)?)],
        dilation: [pos(f.scalar_i32(t, dil_h, 1)?), pos(f.scalar_i32(t, dil_w, 1)?)],
        act: Activation::from(f.scalar_u8(t, act_slot, 0)?)?,
    })
}

impl Model {
    /// Reads a `.tflite` model. Operators outside the supported set, quantized tensors other than float16 weights,
    /// and every index or offset that leaves the file are errors.
    pub fn from_bytes(bytes: &[u8]) -> Result<Model, String> {
        if bytes.len() < 8 || &bytes[4..8] != b"TFL3" {
            return Err("not a TensorFlow Lite model (no TFL3 identifier)".into());
        }
        let f = Flat::new(bytes);
        let root = f.root()?;
        let version = f.scalar_u32(root, 0, 0)?;
        let description = f.string(root, 3)?;
        let codes_v = f.vector(root, 1)?.ok_or("the model has no operator codes")?;
        let mut codes = Vec::with_capacity(codes_v.len);
        for k in 0..codes_v.len {
            let c = f.table_at(codes_v, k)?;
            let deprecated = f.scalar_u8(c, 0, 0)? as i32;
            let builtin = f.scalar_i32(c, 3, 0)?;
            codes.push(builtin.max(deprecated));
        }
        let buffers_v = f.vector(root, 4)?.ok_or("the model has no buffers")?;
        let subgraphs = f.vector(root, 2)?.ok_or("the model has no subgraph")?;
        let g = f.table_at(subgraphs, 0)?;
        let tensors_v = f.vector(g, 0)?.ok_or("the subgraph has no tensors")?;
        let mut tensors = Vec::with_capacity(tensors_v.len);
        for k in 0..tensors_v.len {
            let t = f.table_at(tensors_v, k)?;
            let shape: Vec<usize> = f.i32s(t, 0)?.iter().map(|d| (*d).max(1) as usize).collect();
            let dtype = f.scalar_u8(t, 1, FLOAT32)?;
            let name = f.string(t, 3)?;
            if let Some(q) = f.table(t, 4)? {
                if f.vector(q, 2)?.is_some_and(|v| v.len > 0) {
                    return Err(format!("tensor {name} is quantized, which is not supported"));
                }
            }
            let buffer = f.scalar_u32(t, 2, 0)? as usize;
            let mut data: &[u8] = &[];
            if buffer > 0 && buffer < buffers_v.len {
                let b = f.table_at(buffers_v, buffer)?;
                data = f.bytes_of(b, 0)?;
                let (off, size) = (f.scalar_u64(b, 1, 0)? as usize, f.scalar_u64(b, 2, 0)? as usize);
                if data.is_empty() && off > 1 && size > 0 {
                    data = bytes.get(off..off.checked_add(size).ok_or("buffer offset")?).ok_or("an external buffer runs past the file")?;
                }
            }
            let count: usize = shape.iter().product();
            let constant = if data.is_empty() {
                Constant::None
            } else {
                match dtype {
                    FLOAT32 if data.len() == 4 * count => Constant::F32(data.as_chunks::<4>().0.iter().map(|c| f32::from_le_bytes(*c)).collect()),
                    FLOAT16 if data.len() == 2 * count => Constant::F16(data.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()),
                    INT32 if data.len() == 4 * count => Constant::I32(data.as_chunks::<4>().0.iter().map(|c| i32::from_le_bytes(*c)).collect()),
                    _ => return Err(format!("tensor {name}: type {dtype} with {} bytes for {count} values is not supported", data.len())),
                }
            };
            tensors.push(Tensor { name, shape, constant });
        }
        let n = tensors.len();
        let inputs = f.i32s(g, 1)?.into_iter().map(|i| index(i, n)).collect::<Result<Vec<_>, _>>()?;
        let outputs = f.i32s(g, 2)?.into_iter().map(|i| index(i, n)).collect::<Result<Vec<_>, _>>()?;
        let ops_v = f.vector(g, 3)?.ok_or("the subgraph has no operators")?;
        let mut ops = Vec::with_capacity(ops_v.len);
        for k in 0..ops_v.len {
            let o = f.table_at(ops_v, k)?;
            let code = *codes.get(f.scalar_u32(o, 0, 0)? as usize).ok_or("operator code index out of range")?;
            let ins = f.i32s(o, 1)?;
            let outs = f.i32s(o, 2)?;
            let opt = f.table(o, 4)?;
            let x = index(*ins.first().ok_or("an operator has no input")?, n)?;
            let out = index(*outs.first().ok_or("an operator has no output")?, n)?;
            let second = || -> Result<usize, String> { index(*ins.get(1).ok_or("an operator lacks its second input")?, n) };
            ops.push(match code {
                CONV_2D => Op::Conv { x, w: second()?, b: optional(ins.get(2), n)?, out, win: window(&f, opt, false)? },
                DEPTHWISE_CONV_2D => Op::Depthwise { x, w: second()?, b: optional(ins.get(2), n)?, out, win: window(&f, opt, true)? },
                MAX_POOL_2D => {
                    let t = opt.ok_or("a pooling has no options")?;
                    let win = Window {
                        same: f.scalar_u8(t, 0, 0)? == 0,
                        stride: [f.scalar_i32(t, 2, 1)?.max(1) as usize, f.scalar_i32(t, 1, 1)?.max(1) as usize],
                        dilation: [1, 1],
                        act: Activation::from(f.scalar_u8(t, 5, 0)?)?,
                    };
                    Op::Pool { x, out, win, filter: [f.scalar_i32(t, 4, 1)?.max(1) as usize, f.scalar_i32(t, 3, 1)?.max(1) as usize] }
                }
                ADD => Op::Add { a: x, b: second()?, out, act: Activation::from(match opt { Some(t) => f.scalar_u8(t, 0, 0)?, None => 0 })? },
                PAD => Op::Pad { x, pads: second()?, out },
                RESHAPE => Op::Reshape { x, out },
                CONCATENATION => {
                    let t = opt.ok_or("a concatenation has no options")?;
                    let xs = ins.iter().map(|i| index(*i, n)).collect::<Result<Vec<_>, _>>()?;
                    Op::Concat { xs, out, axis: f.scalar_i32(t, 0, 0)?, act: Activation::from(f.scalar_u8(t, 1, 0)?)? }
                }
                DEQUANTIZE => Op::Dequantize { x, out },
                RELU => Op::Relu { x, out },
                PRELU => Op::Prelu { x, alpha: second()?, out },
                other => return Err(format!("operator {other} is not supported by this reader")),
            });
        }
        Ok(Model { tensors, ops, inputs, outputs, version, description })
    }

    pub fn input_shape(&self, k: usize) -> Option<&[usize]> {
        self.inputs.get(k).map(|t| self.tensors[*t].shape.as_slice())
    }

    pub fn output_shape(&self, k: usize) -> Option<&[usize]> {
        self.outputs.get(k).map(|t| self.tensors[*t].shape.as_slice())
    }

    pub fn output_name(&self, k: usize) -> Option<&str> {
        self.outputs.get(k).map(|t| self.tensors[*t].name.as_str())
    }

    /// Runs the model on float32 inputs (row-major NHWC, one per model input) and returns every output.
    pub fn run(&self, inputs: &[&[f32]]) -> Result<Vec<Vec<f32>>, String> {
        let n = self.tensors.len();
        let mut values: Vec<Option<Vec<f32>>> = vec![None; n];
        for (k, t) in self.inputs.iter().enumerate() {
            let data = inputs.get(k).ok_or("too few inputs")?;
            if data.len() != self.tensors[*t].shape.iter().product::<usize>() {
                return Err(format!("input {k} holds {} values, the model wants {:?}", data.len(), self.tensors[*t].shape));
            }
            values[*t] = Some(data.to_vec());
        }
        for (k, t) in self.tensors.iter().enumerate() {
            if let Constant::F32(v) = &t.constant {
                values[k] = Some(v.clone());
            }
        }
        for op in &self.ops {
            let (out, data) = self.eval(op, &values)?;
            values[out] = Some(data);
        }
        self.outputs.iter().map(|t| values[*t].clone().ok_or_else(|| format!("output {} was never computed", self.tensors[*t].name))).collect()
    }

    fn get<'v>(&self, values: &'v [Option<Vec<f32>>], t: usize) -> Result<&'v [f32], String> {
        values[t].as_deref().ok_or_else(|| format!("tensor {} is read before it is computed", self.tensors[t].name))
    }

    fn dims4(&self, t: usize) -> [usize; 4] {
        let s = &self.tensors[t].shape;
        let mut d = [1usize; 4];
        for (i, v) in s.iter().rev().take(4).enumerate() {
            d[3 - i] = *v;
        }
        d
    }

    fn eval(&self, op: &Op, values: &[Option<Vec<f32>>]) -> Result<(usize, Vec<f32>), String> {
        Ok(match op {
            Op::Conv { x, w, b, out, win } | Op::Depthwise { x, w, b, out, win } => {
                let depthwise = matches!(op, Op::Depthwise { .. });
                let input = self.get(values, *x)?;
                let weights = self.get(values, *w)?;
                let bias = match b {
                    Some(b) => Some(self.get(values, *b)?),
                    None => None,
                };
                let [_, h, wd, c] = self.dims4(*x);
                let [_, oh, ow, oc] = self.dims4(*out);
                let [wo, kh, kw, wi] = self.dims4(*w);
                let pad = |o: usize, k: usize, s: usize, d: usize, i: usize| if win.same { ((o - 1) * s + (k - 1) * d + 1).saturating_sub(i) / 2 } else { 0 };
                let (pt, pl) = (pad(oh, kh, win.stride[0], win.dilation[0], h), pad(ow, kw, win.stride[1], win.dilation[1], wd));
                let mut o = vec![0.0f32; oh * ow * oc];
                if depthwise {
                    if wo != 1 || wi != oc || oc % c != 0 {
                        return Err("a depthwise filter does not match its tensors".into());
                    }
                    let m = oc / c;
                    for oy in 0..oh {
                        for ox in 0..ow {
                            let cell = &mut o[(oy * ow + ox) * oc..(oy * ow + ox + 1) * oc];
                            for (k, v) in cell.iter_mut().enumerate() {
                                *v = bias.map_or(0.0, |b| b[k]);
                            }
                            for ky in 0..kh {
                                let iy = (oy * win.stride[0] + ky * win.dilation[0]) as isize - pt as isize;
                                if iy < 0 || iy as usize >= h {
                                    continue;
                                }
                                for kx in 0..kw {
                                    let ix = (ox * win.stride[1] + kx * win.dilation[1]) as isize - pl as isize;
                                    if ix < 0 || ix as usize >= wd {
                                        continue;
                                    }
                                    let src = &input[(iy as usize * wd + ix as usize) * c..][..c];
                                    let filt = &weights[(ky * kw + kx) * oc..][..oc];
                                    for (k, v) in cell.iter_mut().enumerate() {
                                        *v += src[k / m] * filt[k];
                                    }
                                }
                            }
                            for v in cell.iter_mut() {
                                *v = win.act.apply(*v);
                            }
                        }
                    }
                } else {
                    if wo != oc || wi != c {
                        return Err("a convolution filter does not match its tensors".into());
                    }
                    for oy in 0..oh {
                        for ox in 0..ow {
                            let cell = &mut o[(oy * ow + ox) * oc..(oy * ow + ox + 1) * oc];
                            for (k, v) in cell.iter_mut().enumerate() {
                                *v = bias.map_or(0.0, |b| b[k]);
                            }
                            for ky in 0..kh {
                                let iy = (oy * win.stride[0] + ky * win.dilation[0]) as isize - pt as isize;
                                if iy < 0 || iy as usize >= h {
                                    continue;
                                }
                                for kx in 0..kw {
                                    let ix = (ox * win.stride[1] + kx * win.dilation[1]) as isize - pl as isize;
                                    if ix < 0 || ix as usize >= wd {
                                        continue;
                                    }
                                    let src = &input[(iy as usize * wd + ix as usize) * c..][..c];
                                    for (k, v) in cell.iter_mut().enumerate() {
                                        let filt = &weights[((k * kh + ky) * kw + kx) * c..][..c];
                                        *v += src.iter().zip(filt).map(|(a, b)| a * b).sum::<f32>();
                                    }
                                }
                            }
                            for v in cell.iter_mut() {
                                *v = win.act.apply(*v);
                            }
                        }
                    }
                }
                (*out, o)
            }
            Op::Pool { x, out, win, filter } => {
                let input = self.get(values, *x)?;
                let [_, h, wd, c] = self.dims4(*x);
                let [_, oh, ow, _] = self.dims4(*out);
                let pad = |o: usize, k: usize, s: usize, i: usize| if win.same { ((o - 1) * s + k).saturating_sub(i) / 2 } else { 0 };
                let (pt, pl) = (pad(oh, filter[0], win.stride[0], h), pad(ow, filter[1], win.stride[1], wd));
                let mut o = vec![f32::NEG_INFINITY; oh * ow * c];
                for oy in 0..oh {
                    for ox in 0..ow {
                        let cell = &mut o[(oy * ow + ox) * c..(oy * ow + ox + 1) * c];
                        for ky in 0..filter[0] {
                            let iy = (oy * win.stride[0] + ky) as isize - pt as isize;
                            if iy < 0 || iy as usize >= h {
                                continue;
                            }
                            for kx in 0..filter[1] {
                                let ix = (ox * win.stride[1] + kx) as isize - pl as isize;
                                if ix < 0 || ix as usize >= wd {
                                    continue;
                                }
                                let src = &input[(iy as usize * wd + ix as usize) * c..][..c];
                                for (v, s) in cell.iter_mut().zip(src) {
                                    *v = v.max(*s);
                                }
                            }
                        }
                        for v in cell.iter_mut() {
                            *v = win.act.apply(if v.is_finite() { *v } else { 0.0 });
                        }
                    }
                }
                (*out, o)
            }
            Op::Add { a, b, out, act } => {
                let (va, vb) = (self.get(values, *a)?, self.get(values, *b)?);
                let (sa, sb, so) = (self.dims4(*a), self.dims4(*b), self.dims4(*out));
                let total: usize = so.iter().product();
                let mut o = vec![0.0f32; total];
                let at = |s: [usize; 4], i: [usize; 4]| (((i[0] % s[0]) * s[1] + i[1] % s[1]) * s[2] + i[2] % s[2]) * s[3] + i[3] % s[3];
                for (k, v) in o.iter_mut().enumerate() {
                    let i = [k / (so[1] * so[2] * so[3]), (k / (so[2] * so[3])) % so[1], (k / so[3]) % so[2], k % so[3]];
                    *v = act.apply(va[at(sa, i)] + vb[at(sb, i)]);
                }
                (*out, o)
            }
            Op::Pad { x, pads, out } => {
                let input = self.get(values, *x)?;
                let Constant::I32(p) = &self.tensors[*pads].constant else { return Err("a pad has no constant paddings".into()) };
                let si = self.dims4(*x);
                let so = self.dims4(*out);
                let rank = self.tensors[*x].shape.len();
                let mut before = [0usize; 4];
                for d in 0..rank.min(4) {
                    before[4 - rank + d] = (*p.get(2 * d).ok_or("paddings too short")?).max(0) as usize;
                }
                let mut o = vec![0.0f32; so.iter().product()];
                for n in 0..si[0] {
                    for y in 0..si[1] {
                        for xx in 0..si[2] {
                            let src = &input[((n * si[1] + y) * si[2] + xx) * si[3]..][..si[3]];
                            let base = (((n + before[0]) * so[1] + y + before[1]) * so[2] + xx + before[2]) * so[3] + before[3];
                            o[base..base + si[3]].copy_from_slice(src);
                        }
                    }
                }
                (*out, o)
            }
            Op::Reshape { x, out } => {
                let input = self.get(values, *x)?;
                if input.len() != self.tensors[*out].shape.iter().product::<usize>() {
                    return Err("a reshape changes the number of values".into());
                }
                (*out, input.to_vec())
            }
            Op::Concat { xs, out, axis, act } => {
                let shape = &self.tensors[*out].shape;
                let rank = shape.len() as i32;
                let axis = if *axis < 0 { axis + rank } else { *axis } as usize;
                let outer: usize = shape[..axis].iter().product();
                let mut o = Vec::with_capacity(shape.iter().product());
                let parts: Vec<(&[f32], usize)> = xs.iter().map(|t| -> Result<(&[f32], usize), String> { Ok((self.get(values, *t)?, self.tensors[*t].shape[axis..].iter().product())) }).collect::<Result<_, _>>()?;
                for i in 0..outer {
                    for (v, inner) in &parts {
                        o.extend(v[i * inner..(i + 1) * inner].iter().map(|x| act.apply(*x)));
                    }
                }
                (*out, o)
            }
            Op::Dequantize { x, out } => match &self.tensors[*x].constant {
                Constant::F16(v) => (*out, v.iter().map(|h| half(*h)).collect()),
                _ => (*out, self.get(values, *x)?.to_vec()),
            },
            Op::Relu { x, out } => (*out, self.get(values, *x)?.iter().map(|v| v.max(0.0)).collect()),
            Op::Prelu { x, alpha, out } => {
                let input = self.get(values, *x)?;
                let a = self.get(values, *alpha)?;
                let len = a.len().max(1);
                (*out, input.iter().enumerate().map(|(k, v)| if *v >= 0.0 { *v } else { *v * a[k % len] }).collect())
            }
        })
    }
}

/// An IEEE 754 binary16 value as f32.
pub fn half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let exp = ((h >> 10) & 0x1f) as i32;
    let frac = (h & 0x3ff) as f32;
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => {
            if frac == 0.0 {
                sign * f32::INFINITY
            } else {
                f32::NAN
            }
        }
        _ => sign * (1.0 + frac / 1024.0) * 2f32.powi(exp - 15),
    }
}
