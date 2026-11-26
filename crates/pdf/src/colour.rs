//! What the numbers of a colour mean: PDF's colour spaces, all brought
//! to RGB.
//!
//! Colour management proper (profiles, rendering intents) is left out:
//! a calibrated space is treated as the plain one with as many
//! components, which on a screen is rarely told apart.

use crate::file::File;
use crate::object::{Dict, Object};

#[derive(Debug, Clone)]
pub(crate) enum Space {
    Grey,
    Rgb,
    Cmyk,
    /// L*, a*, b*.
    Lab,
    /// Indices into a table of RGB colours.
    Indexed(Vec<[u8; 3]>),
    /// Named inks (a spot colour, or several): `inputs` amounts, which
    /// `tint` turns into a colour of `base`.
    Tint {
        inputs: usize,
        base: Box<Space>,
        tint: Option<Function>,
    },
    /// Painting with a pattern or a shading rather than a colour.
    Pattern,
}

impl Space {
    /// How many numbers make a colour.
    pub fn components(&self) -> usize {
        match self {
            Space::Grey | Space::Indexed(_) => 1,
            Space::Rgb | Space::Lab => 3,
            Space::Cmyk => 4,
            Space::Tint { inputs, .. } => *inputs,
            Space::Pattern => 0,
        }
    }

    /// Read a colour space as a file gives it: a name or an array.
    /// Names that a page defines itself are for the caller to look up.
    pub fn parse(file: &File, object: &Object) -> Option<Space> {
        match file.resolve(object) {
            Object::Name(name) => match &*name {
                "DeviceGray" | "CalGray" | "G" => Some(Space::Grey),
                "DeviceRGB" | "CalRGB" | "RGB" => Some(Space::Rgb),
                "DeviceCMYK" | "CMYK" => Some(Space::Cmyk),
                "Pattern" => Some(Space::Pattern),
                _ => None,
            },
            Object::Array(items) => match file.resolve(items.first()?).as_name()? {
                "DeviceGray" | "CalGray" | "G" => Some(Space::Grey),
                "DeviceRGB" | "CalRGB" | "RGB" => Some(Space::Rgb),
                "DeviceCMYK" | "CMYK" => Some(Space::Cmyk),
                "Lab" => Some(Space::Lab),
                "Pattern" => Some(Space::Pattern),
                // A colour profile: go by its number of components.
                "ICCBased" => {
                    match file.dict(items.get(1)?).and_then(|profile| file.value(&profile, "N").as_int()) {
                        Some(1) => Some(Space::Grey),
                        Some(4) => Some(Space::Cmyk),
                        _ => Some(Space::Rgb),
                    }
                }
                "Indexed" | "I" => {
                    let base = Space::parse(file, items.get(1)?)?;
                    let table = match file.resolve(items.get(3)?) {
                        Object::String(bytes) => bytes.to_vec(),
                        stream @ Object::Stream(..) => file.stream(&stream)?,
                        _ => return None,
                    };
                    let entry = base.components().max(1);
                    Some(Space::Indexed(table.chunks_exact(entry).map(|c| base.rgb(c)).collect()))
                }
                kind @ ("Separation" | "DeviceN") => {
                    let inputs = match kind {
                        "DeviceN" => file.resolve(items.get(1)?).as_array()?.len(),
                        _ => 1,
                    };
                    let base = Box::new(Space::parse(file, items.get(2)?)?);
                    let tint = items.get(3).and_then(|function| Function::parse(file, function));
                    Some(Space::Tint { inputs, base, tint })
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// A colour given as numbers (0 to 1 each; an index for indexed
    /// colours, L* a* b* as they are) in RGB.
    pub fn rgb_of(&self, c: &[f64]) -> [u8; 3] {
        let at = |index: usize| c.get(index).copied().unwrap_or(0.0);
        let byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        match self {
            Space::Grey | Space::Pattern => [byte(at(0)); 3],
            Space::Rgb => [byte(at(0)), byte(at(1)), byte(at(2))],
            Space::Cmyk => {
                let mix = |ink: f64| byte((1.0 - ink.clamp(0.0, 1.0)) * (1.0 - at(3).clamp(0.0, 1.0)));
                [mix(at(0)), mix(at(1)), mix(at(2))]
            }
            Space::Lab => lab(at(0), at(1), at(2)),
            Space::Indexed(colours) => colours.get(at(0).max(0.0) as usize).copied().unwrap_or([0; 3]),
            Space::Tint { base, tint, .. } => match tint.as_ref().and_then(|tint| tint.eval(c)) {
                Some(colour) => base.rgb_of(&colour),
                // Not knowing the ink, take it for black.
                None => [byte(1.0 - c.iter().copied().fold(0.0, f64::max)); 3],
            },
        }
    }

    /// A colour given as one byte per component, as image samples are.
    pub fn rgb(&self, c: &[u8]) -> [u8; 3] {
        match self {
            Space::Grey | Space::Pattern => [c[0]; 3],
            Space::Rgb => [c[0], c[1], c[2]],
            Space::Cmyk => {
                let mix = |ink: u8| ((255 - u16::from(ink)) * (255 - u16::from(c[3])) / 255) as u8;
                [mix(c[0]), mix(c[1]), mix(c[2])]
            }
            Space::Indexed(colours) => colours.get(usize::from(c[0])).copied().unwrap_or([0; 3]),
            Space::Lab => lab(f64::from(c[0]) / 2.55, f64::from(c[1]) - 128.0, f64::from(c[2]) - 128.0),
            Space::Tint { .. } => {
                let amounts: Vec<f64> = c.iter().map(|&value| f64::from(value) / 255.0).collect();
                self.rgb_of(&amounts)
            }
        }
    }
}

/// L*a*b* (white point D50, near enough) to sRGB.
fn lab(l: f64, a: f64, b: f64) -> [u8; 3] {
    let fy = (l + 16.0) / 116.0;
    let unfold =
        |f: f64| if f > 6.0 / 29.0 { f * f * f } else { 3.0 * (6.0f64 / 29.0).powi(2) * (f - 4.0 / 29.0) };
    let (x, y, z) = (0.9642 * unfold(fy + a / 500.0), unfold(fy), 0.8249 * unfold(fy - b / 200.0));
    let linear = [
        3.1339 * x - 1.6169 * y - 0.4906 * z,
        -0.9788 * x + 1.9161 * y + 0.0335 * z,
        0.0719 * x - 0.2290 * y + 1.4052 * z,
    ];
    linear.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let gamma = if v <= 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (gamma * 255.0 + 0.5) as u8
    })
}

/// A function of the file's: here, what turns amounts of ink into a
/// colour.
#[derive(Debug, Clone)]
pub(crate) enum Function {
    /// From `c0` at 0 to `c1` at 1, along a power curve.
    Exponential { c0: Vec<f64>, c1: Vec<f64>, n: f64 },
    /// A small program in PostScript's stack language.
    Calculator(Vec<Step>),
}

#[derive(Debug, Clone)]
pub(crate) enum Step {
    Number(f64),
    Operator(Box<str>),
    /// `{ ... }`: steps kept for an `if` or `ifelse` to run.
    Block(Vec<Step>),
}

impl Function {
    fn parse(file: &File, object: &Object) -> Option<Function> {
        let numbers = |dict: &Dict, key: &str| -> Option<Vec<f64>> {
            Some(
                file.value(dict, key)
                    .as_array()?
                    .iter()
                    .filter_map(|n| file.resolve(n).as_number())
                    .collect(),
            )
        };
        match file.resolve(object) {
            Object::Dict(dict) if file.value(&dict, "FunctionType").as_int() == Some(2) => {
                Some(Function::Exponential {
                    c0: numbers(&dict, "C0").unwrap_or_else(|| vec![0.0]),
                    c1: numbers(&dict, "C1").unwrap_or_else(|| vec![1.0]),
                    n: file.value(&dict, "N").as_number().unwrap_or(1.0),
                })
            }
            Object::Stream(dict, start) if file.value(&dict, "FunctionType").as_int() == Some(4) => {
                let program = file.stream_data(&dict, start)?;
                let text = String::from_utf8_lossy(&program);
                let mut words = text.split_whitespace().flat_map(split_braces).peekable();
                (words.next() == Some("{")).then(|| Function::Calculator(block(&mut words)))
            }
            _ => None,
        }
    }

    fn eval(&self, input: &[f64]) -> Option<Vec<f64>> {
        match self {
            Function::Exponential { c0, c1, n } => {
                let x = input.first()?.clamp(0.0, 1.0).powf(*n);
                Some(c0.iter().zip(c1).map(|(from, to)| from + x * (to - from)).collect())
            }
            Function::Calculator(steps) => {
                let mut stack = input.to_vec();
                run(steps, &mut stack, 0)?;
                Some(stack)
            }
        }
    }
}

/// "{dup" and "}" may be written without spaces around the braces.
fn split_braces(word: &str) -> impl Iterator<Item = &str> {
    let mut rest = word;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = match rest.find(['{', '}']) {
            Some(0) => 1,
            Some(at) => at,
            None => rest.len(),
        };
        let (piece, tail) = rest.split_at(end);
        rest = tail;
        Some(piece)
    })
}

fn block<'a>(words: &mut impl Iterator<Item = &'a str>) -> Vec<Step> {
    let mut steps = Vec::new();
    while let Some(word) = words.next() {
        match word {
            "}" => break,
            "{" => steps.push(Step::Block(block(words))),
            _ => steps.push(match word.parse() {
                Ok(number) => Step::Number(number),
                Err(_) => Step::Operator(word.into()),
            }),
        }
    }
    steps
}

/// Run calculator steps. `None` if the program is not well formed.
fn run(steps: &[Step], stack: &mut Vec<f64>, depth: u32) -> Option<()> {
    if depth > 16 {
        return None;
    }
    let truth = |flag: bool| if flag { 1.0 } else { 0.0 };
    let mut blocks: Vec<&[Step]> = Vec::new();
    for step in steps {
        let name = match step {
            Step::Number(number) => {
                stack.push(*number);
                continue;
            }
            Step::Block(inner) => {
                blocks.push(inner);
                continue;
            }
            Step::Operator(name) => &**name,
        };
        match name {
            "true" => stack.push(1.0),
            "false" => stack.push(0.0),
            "dup" => stack.push(*stack.last()?),
            "pop" => drop(stack.pop()?),
            "exch" => {
                let n = stack.len();
                stack.swap(n.checked_sub(2)?, n - 1);
            }
            "copy" => {
                let count = stack.pop()? as usize;
                let from = stack.len().checked_sub(count)?;
                stack.extend_from_within(from..);
            }
            "index" => {
                let back = stack.pop()? as usize;
                stack.push(*stack.get(stack.len().checked_sub(back + 1)?)?);
            }
            "roll" => {
                let (by, count) = (stack.pop()? as i64, stack.pop()? as usize);
                let from = stack.len().checked_sub(count)?;
                if count > 0 {
                    stack[from..].rotate_right(by.rem_euclid(count as i64) as usize);
                }
            }
            "if" => {
                let then = blocks.pop()?;
                if stack.pop()? != 0.0 {
                    run(then, stack, depth + 1)?;
                }
            }
            "ifelse" => {
                let (otherwise, then) = (blocks.pop()?, blocks.pop()?);
                run(if stack.pop()? != 0.0 { then } else { otherwise }, stack, depth + 1)?;
            }
            "neg" | "abs" | "sqrt" | "sin" | "cos" | "ln" | "log" | "cvi" | "cvr" | "floor" | "ceiling"
            | "round" | "truncate" | "not" => {
                let x = stack.pop()?;
                stack.push(match name {
                    "neg" => -x,
                    "abs" => x.abs(),
                    "sqrt" => x.max(0.0).sqrt(),
                    "sin" => x.to_radians().sin(),
                    "cos" => x.to_radians().cos(),
                    "ln" => x.ln(),
                    "log" => x.log10(),
                    "cvi" | "truncate" => x.trunc(),
                    "floor" => x.floor(),
                    "ceiling" => x.ceil(),
                    "round" => x.round(),
                    "not" => truth(x == 0.0),
                    _ => x,
                });
            }
            _ => {
                let (b, a) = (stack.pop()?, stack.pop()?);
                stack.push(match name {
                    "add" => a + b,
                    "sub" => a - b,
                    "mul" => a * b,
                    "div" => a / b,
                    "idiv" => (a / b).trunc(),
                    "mod" => a % b,
                    "exp" => a.powf(b),
                    "atan" => a.atan2(b).to_degrees().rem_euclid(360.0),
                    "eq" => truth(a == b),
                    "ne" => truth(a != b),
                    "gt" => truth(a > b),
                    "ge" => truth(a >= b),
                    "lt" => truth(a < b),
                    "le" => truth(a <= b),
                    "and" => truth(a != 0.0 && b != 0.0),
                    "or" => truth(a != 0.0 || b != 0.0),
                    "xor" => truth((a != 0.0) != (b != 0.0)),
                    _ => return None,
                });
            }
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::tests::{build, stream};

    fn space(objects: &[&[u8]]) -> Space {
        let mut all: Vec<&[u8]> = vec![b"<< /Type /Catalog /S 2 0 R >>"];
        all.extend(objects);
        let file = File::load(build(&all)).unwrap();
        Space::parse(&file, file.root().unwrap().get("S").unwrap()).unwrap()
    }

    #[test]
    fn plain_spaces() {
        assert_eq!(Space::Grey.rgb_of(&[0.5]), [128; 3]);
        assert_eq!(Space::Rgb.rgb_of(&[1.0, 0.0, 2.0]), [255, 0, 255]);
        assert_eq!(Space::Cmyk.rgb_of(&[0.0, 1.0, 1.0, 0.0]), [255, 0, 0]);
        assert_eq!(Space::Cmyk.rgb(&[0, 0, 0, 255]), [0, 0, 0]);
        assert_eq!(
            (Space::Lab.rgb_of(&[100.0, 0.0, 0.0]), Space::Lab.rgb(&[0, 128, 128])),
            ([255; 3], [0; 3])
        );
        let [r, g, b] = Space::Lab.rgb_of(&[50.0, 70.0, 50.0]);
        assert!(r > 200 && g < 80 && b < 80, "a red: {r} {g} {b}");
        assert_eq!(
            (Space::Cmyk.components(), Space::Lab.components(), Space::Pattern.components()),
            (4, 3, 0)
        );
    }

    #[test]
    fn spaces_the_file_defines() {
        let palette = space(&[b"[/Indexed /DeviceRGB 1 <010203 090807>]"]);
        assert_eq!(
            (palette.rgb(&[1]), palette.rgb_of(&[0.0]), palette.rgb(&[7])),
            ([9, 8, 7], [1, 2, 3], [0; 3])
        );
        let profile = stream("/N 4", b"");
        assert!(matches!(space(&[b"[/ICCBased 3 0 R]", &profile]), Space::Cmyk));
        // A spot colour that is pure cyan at full strength.
        let spot = space(&[
            b"[/Separation /Sky /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [1 0 0 0] /N 1 >>]",
        ]);
        assert_eq!((spot.components(), spot.rgb_of(&[1.0]), spot.rgb(&[0])), (1, [0, 255, 255], [255; 3]));
        // The same by a calculator program; and an ink nothing is known of.
        let program = stream(
            "/FunctionType 4 /Domain [0 1] /Range [0 1 0 1 0 1 0 1]",
            b"{dup 0.5 gt {0 exch 0 0} {pop 0 0 0 1} ifelse}",
        );
        let spot = space(&[b"[/Separation /Odd /DeviceCMYK 3 0 R]", &program]);
        assert_eq!((spot.rgb_of(&[1.0]), spot.rgb_of(&[0.2])), ([255, 0, 255], [0; 3]));
        let unknown = space(&[b"[/DeviceN [/A /B] /DeviceRGB 9 0 R]"]);
        assert_eq!((unknown.components(), unknown.rgb_of(&[0.0, 1.0])), (2, [0; 3]));
    }

    #[test]
    fn calculator_operators() {
        let eval = |program: &str, input: &[f64]| {
            let mut words = program.split_whitespace().flat_map(split_braces);
            assert_eq!(words.next(), Some("{"));
            Function::Calculator(block(&mut words)).eval(input)
        };
        assert_eq!(eval("{ 2 mul 1 add }", &[3.0]), Some(vec![7.0]));
        assert_eq!(eval("{1 2 3 3 1 roll}", &[]), Some(vec![3.0, 1.0, 2.0]));
        assert_eq!(eval("{2 copy add 1 index}", &[1.0, 5.0]), Some(vec![1.0, 5.0, 6.0, 5.0]));
        assert_eq!(eval("{dup 0 lt {neg} if 7 2 idiv}", &[-4.0]), Some(vec![4.0, 3.0]));
        assert_eq!((eval("{add}", &[1.0]), eval("{frobnicate}", &[1.0, 2.0])), (None, None));
    }
}
