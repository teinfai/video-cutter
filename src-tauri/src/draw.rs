use serde::Serialize;
use std::io::{self, Write};
use std::sync::Mutex;
use std::thread;

static TURN: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug)]
enum N {
    C(f32),
    X,
    Y,
    T,
    F(u8, Vec<N>),
}
const FNS: [(&str, usize); 40] = [
    ("+", 2),
    ("-", 2),
    ("*", 2),
    ("/", 2),
    ("neg", 1),
    ("pow", 2),
    ("sin", 1),
    ("cos", 1),
    ("tan", 1),
    ("exp", 1),
    ("log", 1),
    ("sqrt", 1),
    ("abs", 1),
    ("floor", 1),
    ("ceil", 1),
    ("round", 1),
    ("trunc", 1),
    ("min", 2),
    ("max", 2),
    ("mod", 2),
    ("hypot", 2),
    ("atan2", 2),
    ("atan", 1),
    ("asin", 1),
    ("acos", 1),
    ("clip", 3),
    ("between", 3),
    ("if", 3),
    ("ifnot", 3),
    ("lt", 2),
    ("lte", 2),
    ("gt", 2),
    ("gte", 2),
    ("eq", 2),
    ("not", 1),
    ("sgn", 1),
    ("tanh", 1),
    ("squish", 1),
    ("gauss", 1),
    ("lerp", 3),
];
fn id(s: &str) -> Option<u8> {
    FNS.iter().position(|f| f.0 == s).map(|i| i as u8)
}
struct P<'a> {
    s: &'a [u8],
    i: usize,
    deep: usize,
}
impl P<'_> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i] == b' ' {
            self.i += 1
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn sum(&mut self) -> Result<N, String> {
        let mut a = self.product()?;
        loop {
            if self.eat(b'+') {
                a = f("+", vec![a, self.product()?])
            } else if self.eat(b'-') {
                a = f("-", vec![a, self.product()?])
            } else {
                return Ok(a);
            }
        }
    }
    fn product(&mut self) -> Result<N, String> {
        let mut a = self.unary()?;
        loop {
            if self.eat(b'*') {
                a = f("*", vec![a, self.unary()?])
            } else if self.eat(b'/') {
                a = f("/", vec![a, self.unary()?])
            } else {
                return Ok(a);
            }
        }
    }
    fn unary(&mut self) -> Result<N, String> {
        self.deep += 1;
        if self.deep > 100 {
            return Err("more than 100 levels".into());
        }
        let a = self.signed();
        self.deep -= 1;
        a
    }
    fn signed(&mut self) -> Result<N, String> {
        if self.eat(b'-') {
            return Ok(f("neg", vec![self.unary()?]));
        }
        if self.eat(b'+') {
            return self.unary();
        }
        let a = self.atom()?;
        if self.eat(b'^') {
            return Ok(f("pow", vec![a, self.unary()?]));
        }
        Ok(a)
    }
    fn atom(&mut self) -> Result<N, String> {
        self.ws();
        if self.eat(b'(') {
            let a = self.sum()?;
            return if self.eat(b')') {
                Ok(a)
            } else {
                Err(format!("missing ) at {}", self.i))
            };
        }
        let from = self.i;
        while self.i < self.s.len()
            && (self.s[self.i].is_ascii_alphanumeric()
                || self.s[self.i] == b'.'
                || self.s[self.i] == b'_')
        {
            self.i += 1
        }
        let w = std::str::from_utf8(&self.s[from..self.i]).unwrap_or("");
        if let Ok(v) = w.parse::<f32>() {
            return Ok(N::C(v));
        }
        match w {
            "X" => return Ok(N::X),
            "Y" => return Ok(N::Y),
            "T" => return Ok(N::T),
            "PI" => return Ok(N::C(std::f32::consts::PI)),
            _ => {}
        }
        if w.is_empty() {
            return Err(format!("something is missing at {from}"));
        }
        let k = id(w).ok_or(format!("unknown name '{w}' at {from}"))?;
        if !self.eat(b'(') {
            return Err(format!("missing ( after {w}"));
        }
        let mut v = vec![self.sum()?];
        while self.eat(b',') {
            v.push(self.sum()?)
        }
        if !self.eat(b')') {
            return Err(format!("missing ) after {w}"));
        }
        let takes = FNS[k as usize].1;
        if matches!(w, "min" | "max") && v.len() >= takes {
            return Ok(v.into_iter().reduce(|a, b| f(w, vec![a, b])).unwrap());
        }
        if v.len() != takes {
            return Err(format!("{w} takes {takes} values"));
        }
        Ok(f(w, v))
    }
}
fn f(s: &str, v: Vec<N>) -> N {
    let n = N::F(id(s).unwrap(), v);
    if let N::F(k, a) = &n {
        let c: Vec<f32> = a
            .iter()
            .filter_map(|x| if let N::C(c) = x { Some(*c) } else { None })
            .collect();
        if c.len() == a.len() {
            return N::C(one(*k, &c));
        }
    }
    n
}
fn parse(s: &str) -> Result<N, String> {
    if s.len() > 4000 {
        return Err("more than 4000 letters".into());
    }
    let mut p = P {
        s: s.as_bytes(),
        i: 0,
        deep: 0,
    };
    let n = p.sum()?;
    p.ws();
    if p.i < s.len() {
        Err(format!(
            "cannot read '{}'",
            s[p.i..].chars().take(20).collect::<String>()
        ))
    } else {
        Ok(n)
    }
}
fn b(v: bool) -> f32 {
    v as u8 as f32
}
#[inline(always)]
fn fsin(x: f32) -> f32 {
    let k = (x * std::f32::consts::FRAC_1_PI).round_ties_even();
    let r = x - k * 3.140625 - k * 9.676_536e-4;
    let q = r * r;
    let s = r * (1.0 + q * (-0.16666654 + q * (0.008_332_161 + q * (-1.9515296e-4))));
    let odd = (k as i32) & 1;
    f32::from_bits(s.to_bits() ^ ((odd as u32) << 31))
}
#[inline(always)]
fn fexp(x: f32) -> f32 {
    let x = x.clamp(-87.0, 88.0);
    let k = (x * std::f32::consts::LOG2_E).round_ties_even();
    let r = x - k * 0.693_359_4 + k * 2.121_944_4e-4;
    let p = 1.0 + r * (1.0 + r * (0.5 + r * (0.16666667 + r * (0.041666486 + r * 0.008333))));
    p * f32::from_bits((((k as i32) + 127) << 23) as u32)
}
fn one(k: u8, a: &[f32]) -> f32 {
    let mut o = [0.0];
    let v: Vec<&[f32]> = a.iter().map(std::slice::from_ref).collect();
    apply(k, &v, &mut o);
    o[0]
}
fn apply(k: u8, a: &[&[f32]], o: &mut [f32]) {
    macro_rules! u {
        ($g:expr) => {
            for (o, x) in o.iter_mut().zip(a[0]) {
                *o = $g(*x)
            }
        };
    }
    macro_rules! d {
        ($g:expr) => {
            for ((o, x), y) in o.iter_mut().zip(a[0]).zip(a[1]) {
                *o = $g(*x, *y)
            }
        };
    }
    macro_rules! t {
        ($g:expr) => {
            for (((o, x), y), z) in o.iter_mut().zip(a[0]).zip(a[1]).zip(a[2]) {
                *o = $g(*x, *y, *z)
            }
        };
    }
    match FNS[k as usize].0 {
        "+" => d!(|x: f32, y: f32| x + y),
        "-" => d!(|x: f32, y: f32| x - y),
        "*" => d!(|x: f32, y: f32| x * y),
        "/" => d!(|x: f32, y: f32| x / y),
        "neg" => u!(|x: f32| -x),
        "sin" => u!(fsin),
        "cos" => u!(|x: f32| fsin(x + std::f32::consts::FRAC_PI_2)),
        "tan" => u!(f32::tan),
        "exp" => u!(fexp),
        "log" => u!(f32::ln),
        "sqrt" => u!(f32::sqrt),
        "abs" => u!(f32::abs),
        "floor" => u!(f32::floor),
        "ceil" => u!(f32::ceil),
        "round" => u!(f32::round),
        "trunc" => u!(f32::trunc),
        "min" => d!(f32::min),
        "max" => d!(f32::max),
        "mod" => d!(|x: f32, y: f32| x - y * (x / y).floor()),
        "hypot" => d!(|x: f32, y: f32| (x * x + y * y).sqrt()),
        "atan2" => d!(f32::atan2),
        "atan" => u!(f32::atan),
        "asin" => u!(f32::asin),
        "acos" => u!(f32::acos),
        "pow" => {
            let e = a[1][0];
            if e.fract() == 0.0 && e.abs() <= 200.0 && a[1].iter().all(|v| *v == e) {
                u!(|x: f32| x.powi(e as i32))
            } else {
                d!(f32::powf)
            }
        }
        "clip" => t!(|x: f32, l: f32, h: f32| x.max(l).min(h)),
        "between" => t!(|x: f32, l: f32, h: f32| b(x >= l && x <= h)),
        "if" => t!(|c: f32, x: f32, y: f32| if c != 0.0 { x } else { y }),
        "ifnot" => t!(|c: f32, x: f32, y: f32| if c == 0.0 { x } else { y }),
        "lt" => d!(|x, y| b(x < y)),
        "lte" => d!(|x, y| b(x <= y)),
        "gt" => d!(|x, y| b(x > y)),
        "gte" => d!(|x, y| b(x >= y)),
        "eq" => d!(|x, y| b(x == y)),
        "not" => u!(|x: f32| b(x == 0.0)),
        "sgn" => u!(|x: f32| b(x > 0.0) - b(x < 0.0)),
        "tanh" => u!(f32::tanh),
        "squish" => u!(|x: f32| 1.0 / (1.0 + fexp(4.0 * x))),
        "gauss" => u!(|x: f32| fexp(-x * x / 2.0) * 0.398_942_3),
        _ => t!(|x: f32, y: f32, z: f32| x + (y - x) * z),
    }
}
fn at(n: &N, t: f32) -> N {
    match n {
        N::T => N::C(t),
        N::F(k, a) => {
            let v: Vec<N> = a.iter().map(|x| at(x, t)).collect();
            let c: Vec<f32> = v
                .iter()
                .filter_map(|x| if let N::C(c) = x { Some(*c) } else { None })
                .collect();
            if c.len() == v.len() {
                N::C(one(*k, &c))
            } else {
                if FNS[*k as usize].0 == "*" && v.iter().any(|x| matches!(x, N::C(c) if *c == 0.0))
                {
                    return N::C(0.0);
                }
                N::F(*k, v)
            }
        }
        _ => n.clone(),
    }
}
fn eval(n: &N, xs: &[f32], y: f32, o: &mut [f32], pool: &mut Vec<Vec<f32>>) {
    match n {
        N::C(c) => o.fill(*c),
        N::X => o.copy_from_slice(xs),
        N::Y => o.fill(y),
        N::T => {}
        N::F(k, a) => {
            let mut v: Vec<Vec<f32>> = Vec::with_capacity(a.len());
            for x in a {
                let mut q = pool.pop().unwrap_or_default();
                q.resize(xs.len(), 0.0);
                eval(x, xs, y, &mut q, pool);
                v.push(q)
            }
            let r: Vec<&[f32]> = v.iter().map(|q| &q[..]).collect();
            apply(*k, &r, o);
            pool.extend(v)
        }
    }
}
#[derive(Clone, PartialEq, Serialize)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub zh: String,
    #[serde(rename = "box")]
    pub area: [f32; 4],
    pub shape: Vec<[f32; 2]>,
    pub on: bool,
    pub dx: String,
    pub dy: String,
    pub light: String,
    pub color: [f32; 3],
    #[serde(flatten)]
    pub painted: Option<Painted>,
}

#[derive(Clone, PartialEq, Serialize)]
pub struct Painted {
    pub picture: String,
    pub at: [f32; 4],
    pub show: String,
}

pub const MOMENTS: [usize; 6] = [0, 47, 94, 141, 188, 235];

struct Art {
    rgba: Vec<u8>,
    w: usize,
    h: usize,
    left: f32,
    top: f32,
    show: N,
}

pub struct Ready {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    dx: N,
    dy: N,
    l: N,
    c: [f32; 3],
    m: Vec<f32>,
    art: Option<Art>,
}

impl Art {
    fn sample(&self, x: f32, y: f32) -> [f32; 4] {
        let (left, top) = (x.floor(), y.floor());
        let (fx, fy) = (x - left, y - top);
        let mut found = [0.0; 4];
        for (dx, dy, weight) in [
            (0, 0, (1.0 - fx) * (1.0 - fy)),
            (1, 0, fx * (1.0 - fy)),
            (0, 1, (1.0 - fx) * fy),
            (1, 1, fx * fy),
        ] {
            let (x, y) = (left as isize + dx, top as isize + dy);
            if (0..self.w as isize).contains(&x) && (0..self.h as isize).contains(&y) {
                let from = (y as usize * self.w + x as usize) * 4;
                for (sum, v) in found.iter_mut().zip(&self.rgba[from..from + 4]) {
                    *sum += *v as f32 * weight
                }
            }
        }
        found
    }
}

fn zero(n: &N) -> bool {
    matches!(n, N::C(c) if *c == 0.0)
}

fn crossings(p: &[[f32; 2]], py: f32) -> Vec<f32> {
    let mut xs: Vec<f32> = (0..p.len())
        .filter_map(|i| {
            let (q, e) = (p[i], p[(i + p.len() - 1) % p.len()]);
            ((q[1] > py) != (e[1] > py)).then(|| (e[0] - q[0]) * (py - q[1]) / (e[1] - q[1]) + q[0])
        })
        .collect();
    xs.sort_by(f32::total_cmp);
    xs
}

pub fn prepare(
    parts: &[Part],
    width: usize,
    height: usize,
    mut paint: impl FnMut(&Painted, usize, usize) -> Option<Vec<u8>>,
) -> Result<Vec<Ready>, Vec<(String, String)>> {
    let k = width as f32 / 1920.0;
    let mut faults = Vec::new();
    let mut ready = Vec::new();
    for part in parts.iter().filter(|p| p.on) {
        let name = &part.name;
        let area = part.area;
        let (x, y) = (
            ((area[0] * k) as usize).min(width),
            ((area[1] * k) as usize).min(height),
        );
        let (w, h) = (
            ((area[2] * k) as usize).min(width - x),
            ((area[3] * k) as usize).min(height - y),
        );
        if w == 0 || h == 0 {
            continue;
        }
        let p: Vec<[f32; 2]> = part.shape.iter().map(|q| [q[0] * k, q[1] * k]).collect();
        let mut m = Vec::new();
        if p.len() > 2 {
            m = vec![0.0; w * h];
            for r in 0..h {
                let xs = crossings(&p, (r + y) as f32 + 0.5);
                for s in xs.as_chunks::<2>().0 {
                    for cx in 0..w {
                        let q = (cx + x) as f32 + 0.5;
                        m[r * w + cx] +=
                            ((q - s[0] + 0.5).clamp(0.0, 1.0)).min((s[1] - q + 0.5).clamp(0.0, 1.0))
                    }
                }
            }
        }
        let mut read = |what: &str, s: &str| {
            parse(s).unwrap_or_else(|e| {
                let shown: String = s.chars().take(80).collect();
                faults.push((
                    name.clone(),
                    format!("part \"{name}\" {what}: {e} in {shown}"),
                ));
                N::C(0.0)
            })
        };
        let (dx, dy, l) = (
            read("dx", &part.dx),
            read("dy", &part.dy),
            read("light", &part.light),
        );
        let show = part.painted.as_ref().map(|q| read("show", &q.show));
        let free = (f32::MIN, f32::MAX);
        let checks = [
            ("dx", Some(&dx), 1.0f32, free),
            ("dy", Some(&dy), 1.0, free),
            ("light", Some(&l), 4.0, (0.0, 255.0)),
            ("show", show.as_ref(), 0.02, (0.0, 1.0)),
        ];
        for (what, n, most, (low, high)) in checks {
            let Some(n) = n else { continue };
            let xs: Vec<f32> = (0..w).map(|i| (i + x) as f32 / k).collect();
            let (mut a, mut b, mut pool, mut top) = (vec![0.0; w], vec![0.0; w], Vec::new(), 0f32);
            for r in (0..h).step_by(4) {
                let at_y = (r + y) as f32 / k;
                eval(&at(n, 0.0), &xs, at_y, &mut a, &mut pool);
                eval(&at(n, 60.0), &xs, at_y, &mut b, &mut pool);
                for (a, b) in a.iter().zip(&b) {
                    top = top.max((a.clamp(low, high) - b.clamp(low, high)).abs())
                }
            }
            if top > most {
                faults.push((
                    name.clone(),
                    format!("part \"{name}\" {what}: T=0 and T=60 differ by {top:.2}"),
                ));
            }
        }
        let art = part.painted.as_ref().zip(show).and_then(|(q, show)| {
            let [left, top, wide, tall] = q.at.map(|v| v * k);
            let (w, h) = (
                wide.round().max(1.0) as usize,
                tall.round().max(1.0) as usize,
            );
            let Some(rgba) = paint(q, w, h) else {
                faults.push((
                    name.clone(),
                    format!("part \"{name}\" picture: the file cannot be opened"),
                ));
                return None;
            };
            Some(Art {
                rgba,
                w,
                h,
                left,
                top,
                show,
            })
        });
        ready.push(Ready {
            x,
            y,
            w,
            h,
            dx,
            dy,
            l,
            c: part.color,
            m,
            art,
        });
    }
    if faults.is_empty() {
        Ok(ready)
    } else {
        Err(faults)
    }
}

pub fn measure(parts: &[Part]) -> String {
    const STEPS: usize = 13;
    let mut found = Vec::new();
    for part in parts.iter().filter(|p| p.on) {
        let [x, y, w, h] = part.area;
        let spot = |from: f32, size: f32, i: usize| from + size * (i as f32 + 0.5) / STEPS as f32;
        let xs: Vec<f32> = (0..STEPS).map(|i| spot(x, w, i)).collect();
        let show = part.painted.as_ref().map_or("0", |q| &q.show);
        let formulas =
            [&part.dx, &part.dy, &part.light, show].map(|s| parse(s).unwrap_or(N::C(0.0)));
        let mut low = [f32::MAX; 4];
        let mut high = [f32::MIN; 4];
        let (mut out, mut pool) = (vec![0.0; STEPS], Vec::new());
        for step in 0..=48 {
            let now = formulas.each_ref().map(|n| at(n, 1.0 + step as f32 * 0.25));
            for row in 0..STEPS {
                let py = spot(y, h, row);
                let cross = crossings(&part.shape, py);
                let inside: Vec<bool> = xs
                    .iter()
                    .map(|&px| {
                        part.shape.len() < 3 || cross.iter().filter(|&&c| c < px).count() % 2 == 1
                    })
                    .collect();
                for (i, formula) in now.iter().enumerate() {
                    eval(formula, &xs, py, &mut out, &mut pool);
                    for (&v, _) in out.iter().zip(&inside).filter(|(_, &inside)| inside) {
                        let v = match i {
                            2 => v.clamp(0.0, 255.0),
                            3 => v.clamp(0.0, 1.0),
                            _ => v,
                        };
                        low[i] = low[i].min(v);
                        high[i] = high[i].max(v);
                    }
                }
            }
        }
        let range = |i: usize| (high[i] - low[i]).max(0.0);
        let moves = range(0).hypot(range(1)).round();
        let light = range(2).round();
        let mut said = Vec::new();
        if moves > 0.0 || light == 0.0 {
            said.push(format!("moves {moves}"));
        }
        if light > 0.0 {
            said.push(format!("light changes {light}"));
        }
        if part.painted.is_some() {
            let (low, high) = (low[3].min(1.0), high[3].max(0.0));
            said.push(format!("visible {low:.1} to {high:.1}"));
        }
        found.push(format!("{}: {}", part.name, said.join(" and ")));
    }
    if found.is_empty() {
        "none".into()
    } else {
        found.join("; ")
    }
}

pub fn moments(part: &Part) -> [usize; 6] {
    let Some(painted) = &part.painted else {
        return MOMENTS;
    };
    let show = parse(&painted.show).unwrap_or(N::C(0.0));
    let [x, y, w, h] = part.area;
    let spot = |from: f32, size: f32, i: usize| from + size * (i as f32 + 0.5) / 5.0;
    let xs: [f32; 5] = std::array::from_fn(|i| spot(x, w, i));
    let (mut out, mut pool) = ([0.0; 5], Vec::new());
    let highest: Vec<f32> = (0..264)
        .map(|frame| {
            let now = at(&show, 1.0 + frame as f32 / 24.0);
            (0..5).fold(0f32, |top, row| {
                eval(&now, &xs, spot(y, h, row), &mut out, &mut pool);
                out.iter().fold(top, |top, v| top.max(v.min(1.0)))
            })
        })
        .collect();
    let best = highest.iter().copied().fold(0f32, f32::max);
    if best < 0.05 {
        return MOMENTS;
    }
    let seen: Vec<usize> = (0..highest.len())
        .filter(|&i| highest[i] >= best / 2.0)
        .collect();
    std::array::from_fn(|i| seen[i * (seen.len() - 1) / 5])
}

fn frame(still: &[u8], width: usize, height: usize, parts: &[Ready], t: f32) -> Vec<u8> {
    let k = width as f32 / 1920.0;
    let mut im: Vec<f32> = still.iter().map(|v| *v as f32).collect();
    let mut pool = Vec::new();
    for p in parts {
        let (dx, dy, l) = (at(&p.dx, t), at(&p.dy, t), at(&p.l, t));
        let xs: Vec<f32> = (0..p.w).map(|i| (i + p.x) as f32 / k).collect();
        let (mut a, mut b, mut c) = (vec![0.0; p.w], vec![0.0; p.w], vec![0.0; p.w]);
        let show = p.art.as_ref().map(|q| at(&q.show, t));
        let mv = show.is_none() && !(zero(&dx) && zero(&dy));
        if show.as_ref().map_or(!mv && zero(&l), zero) {
            continue;
        }
        let from = if mv { im.clone() } else { Vec::new() };
        for r in 0..p.h {
            let y = (r + p.y) as f32 / k;
            if mv {
                eval(&dx, &xs, y, &mut a, &mut pool);
                eval(&dy, &xs, y, &mut b, &mut pool);
                for i in 0..p.w {
                    let m = if p.m.is_empty() {
                        1.0
                    } else {
                        p.m[r * p.w + i].min(1.0)
                    };
                    if m == 0.0 || (a[i] == 0.0 && b[i] == 0.0) {
                        continue;
                    }
                    let sx = ((i + p.x) as f32 - a[i] * k).clamp(0.0, (width - 1) as f32);
                    let sy = ((r + p.y) as f32 - b[i] * k).clamp(0.0, (height - 1) as f32);
                    let (x0, y0) = (sx as usize, sy as usize);
                    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
                    let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
                    for ch in 0..3 {
                        let g = |x: usize, y: usize| from[(y * width + x) * 3 + ch];
                        let v = (g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx) * (1.0 - fy)
                            + (g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx) * fy;
                        let o = &mut im[((r + p.y) * width + i + p.x) * 3 + ch];
                        *o += (v - *o) * m
                    }
                }
            }
            if let (Some(art), Some(show)) = (&p.art, &show) {
                eval(&dx, &xs, y, &mut a, &mut pool);
                eval(&dy, &xs, y, &mut b, &mut pool);
                eval(show, &xs, y, &mut c, &mut pool);
                for i in 0..p.w {
                    let s = c[i].clamp(0.0, 1.0)
                        * if p.m.is_empty() {
                            1.0
                        } else {
                            p.m[r * p.w + i].min(1.0)
                        };
                    let sx = (i + p.x) as f32 - a[i] * k - art.left;
                    let sy = (r + p.y) as f32 - b[i] * k - art.top;
                    if s > 0.0
                        && (-1.0..art.w as f32).contains(&sx)
                        && (-1.0..art.h as f32).contains(&sy)
                    {
                        let v = art.sample(sx, sy);
                        for ch in 0..3 {
                            let o = &mut im[((r + p.y) * width + i + p.x) * 3 + ch];
                            *o += (v[ch] - *o * v[3] / 255.0) * s
                        }
                    }
                }
            }
            if !zero(&l) {
                eval(&l, &xs, y, &mut c, &mut pool);
                for i in 0..p.w {
                    let v = c[i].clamp(0.0, 255.0)
                        * if p.m.is_empty() {
                            1.0
                        } else {
                            p.m[r * p.w + i].min(1.0)
                        };
                    if v > 0.0 {
                        for ch in 0..3 {
                            im[((r + p.y) * width + i + p.x) * 3 + ch] += v * p.c[ch]
                        }
                    }
                }
            }
        }
    }
    im.iter().map(|v| (v + 0.5) as u8).collect()
}

pub fn frames(
    still: &[u8],
    width: usize,
    height: usize,
    ready: &[Ready],
    count: usize,
    mut out: impl Write,
) -> io::Result<()> {
    let at_once = thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(8);
    for first in (0..count).step_by(at_once) {
        let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let batch: Vec<thread::Result<Vec<u8>>> = thread::scope(|scope| {
            let jobs: Vec<_> = (first..count.min(first + at_once))
                .map(|i| scope.spawn(move || frame(still, width, height, ready, i as f32 / 24.0)))
                .collect();
            jobs.into_iter().map(|job| job.join()).collect()
        });
        drop(turn);
        for image in batch {
            out.write_all(&image.map_err(|_| io::Error::other("a frame failed"))?)?;
        }
    }
    Ok(())
}
