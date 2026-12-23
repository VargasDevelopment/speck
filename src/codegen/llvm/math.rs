use super::*;

pub(super) fn declarations(output: &mut String) {
    for name in [
        "fabs", "floor", "ceil", "sin", "cos", "exp", "exp2", "log", "sqrt",
    ] {
        writeln!(output, "declare float @llvm.{name}.f32(float)").unwrap();
    }
    for name in ["minnum", "maxnum", "pow"] {
        writeln!(output, "declare float @llvm.{name}.f32(float, float)").unwrap();
    }
    output.push_str("declare float @tanf(float)\ndeclare float @atan2f(float, float)\ndeclare i32 @llvm.abs.i32(i32, i1)\ndeclare i32 @llvm.smin.i32(i32, i32)\ndeclare i32 @llvm.smax.i32(i32, i32)\n");
}

impl FunctionEmitter<'_> {
    pub(super) fn result(&mut self, code: String) -> String {
        let temp = self.temp();
        self.instruction(format!("{temp} = {code}"));
        temp
    }

    fn lanes(&mut self, value: &Value) -> Vec<String> {
        if let ValueType::Vector(n) = value.value_type() {
            (0..n)
                .map(|i| {
                    self.result(format!(
                        "extractelement <{n} x float> {}, i32 {i}",
                        value.repr
                    ))
                })
                .collect()
        } else {
            vec![value.repr.clone()]
        }
    }

    pub(super) fn pack(&mut self, n: usize, components: Vec<String>) -> Value {
        if n == 1 {
            return Value {
                ty: ValueType::F32.into(),
                repr: components[0].clone(),
            };
        }
        let mut repr = String::from("poison");
        for (i, x) in components.iter().cycle().take(n).enumerate() {
            repr = self.result(format!(
                "insertelement <{n} x float> {repr}, float {x}, i32 {i}"
            ));
        }
        Value {
            ty: ValueType::Vector(n).into(),
            repr,
        }
    }

    pub(super) fn construct(&mut self, n: usize, args: &[Expr]) -> Value {
        let components = args
            .iter()
            .flat_map(|arg| {
                let v = self.expression(arg);
                self.lanes(&v)
            })
            .collect();
        self.pack(n, components)
    }

    pub(super) fn broadcast(&mut self, v: Value, ty: &ValueType) -> Value {
        if let ValueType::Vector(n) = ty
            && v.value_type() == ValueType::F32
        {
            self.pack(*n, vec![v.repr])
        } else {
            v
        }
    }

    pub(super) fn math(&mut self, name: &str, args: &[Expr]) -> Value {
        let values = args
            .iter()
            .map(|arg| self.expression(arg))
            .collect::<Vec<_>>();
        if values[0].value_type() == ValueType::I32 {
            let x = &values[0].repr;
            let repr = if name == "abs" {
                self.result(format!("call i32 @llvm.abs.i32(i32 {x}, i1 false)"))
            } else {
                let y = &values[1].repr;
                let op = if name == "min" { "min" } else { "max" };
                let r = self.result(format!("call i32 @llvm.s{op}.i32(i32 {x}, i32 {y})"));
                if name == "clamp" {
                    self.result(format!(
                        "call i32 @llvm.smin.i32(i32 {r}, i32 {})",
                        values[2].repr
                    ))
                } else {
                    r
                }
            };
            return Value {
                ty: ValueType::I32.into(),
                repr,
            };
        }
        let n = values
            .iter()
            .map(|v| v.value_type().width().unwrap())
            .max()
            .unwrap();
        let lanes = values
            .iter()
            .map(|v| {
                let mut a = self.lanes(v);
                a.resize(n, a[0].clone());
                a
            })
            .collect::<Vec<_>>();
        let a = &lanes[0];
        if matches!(name, "length" | "distance" | "dot" | "normalize") {
            let mut sum = None;
            for i in 0..n {
                let x = if name == "distance" {
                    self.result(format!("fsub float {}, {}", a[i], lanes[1][i]))
                } else {
                    a[i].clone()
                };
                let y = if name == "dot" { &lanes[1][i] } else { &x };
                let prod = self.result(format!("fmul float {x}, {y}"));
                sum = Some(if let Some(s) = sum {
                    self.result(format!("fadd float {s}, {prod}"))
                } else {
                    prod
                });
            }
            let mut repr = sum.unwrap();
            if name != "dot" {
                repr = self.scalar("sqrt", &repr, "", "");
            }
            if name == "normalize" {
                let zero = self.result(format!("fcmp oeq float {repr}, 0.0"));
                let denom = self.result(format!("select i1 {zero}, float 1.0, float {repr}"));
                let parts = a
                    .iter()
                    .map(|x| self.result(format!("fdiv float {x}, {denom}")))
                    .collect();
                return self.pack(n, parts);
            }
            return Value {
                ty: ValueType::F32.into(),
                repr,
            };
        }
        let parts = (0..n)
            .map(|i| {
                if name == "cross" {
                    let b = &lanes[1];
                    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                    let l = self.result(format!("fmul float {}, {}", a[j], b[k]));
                    let r = self.result(format!("fmul float {}, {}", a[k], b[j]));
                    self.result(format!("fsub float {l}, {r}"))
                } else {
                    let lane = |k: usize| lanes.get(k).map_or("", |v| v[i].as_str());
                    self.scalar(name, lane(0), lane(1), lane(2))
                }
            })
            .collect();
        self.pack(n, parts)
    }

    fn scalar(&mut self, name: &str, x: &str, y: &str, z: &str) -> String {
        match name {
            "abs" => self.scalar("fabs", x, y, z),
            "tan" => self.result(format!("call float @tanf(float {x})")),
            "atan2" => self.result(format!("call float @atan2f(float {x}, float {y})")),
            "min" | "max" | "pow" => {
                let op = if name == "pow" {
                    "pow".into()
                } else {
                    format!("{name}num")
                };
                self.result(format!("call float @llvm.{op}.f32(float {x}, float {y})"))
            }
            "fract" | "mod" => {
                let y = if name == "fract" { "1.0" } else { y };
                let q = self.result(format!("fdiv float {x}, {y}"));
                let floor = self.scalar("floor", &q, "", "");
                let p = self.result(format!("fmul float {y}, {floor}"));
                self.result(format!("fsub float {x}, {p}"))
            }
            "clamp" => {
                let t = self.scalar("max", x, y, "");
                self.scalar("min", &t, z, "")
            }
            "saturate" => self.scalar("clamp", x, "0.0", "1.0"),
            "sign" => {
                let pos = self.result(format!("fcmp ogt float {x}, 0.0"));
                let neg = self.result(format!("fcmp olt float {x}, 0.0"));
                let t = self.result(format!("select i1 {pos}, float 1.0, float 0.0"));
                self.result(format!("select i1 {neg}, float -1.0, float {t}"))
            }
            "step" => {
                let cmp = self.result(format!("fcmp oge float {y}, {x}"));
                self.result(format!("select i1 {cmp}, float 1.0, float 0.0"))
            }
            "mix" => {
                let delta = self.result(format!("fsub float {y}, {x}"));
                let term = self.result(format!("fmul float {delta}, {z}"));
                self.result(format!("fadd float {x}, {term}"))
            }
            "smoothstep" => {
                let d = self.result(format!("fsub float {z}, {x}"));
                let span = self.result(format!("fsub float {y}, {x}"));
                let q = self.result(format!("fdiv float {d}, {span}"));
                let t = self.scalar("saturate", &q, "", "");
                let sq = self.result(format!("fmul float {t}, {t}"));
                let two = self.result(format!("fmul float 2.0, {t}"));
                let factor = self.result(format!("fsub float 3.0, {two}"));
                self.result(format!("fmul float {sq}, {factor}"))
            }
            _ => self.result(format!("call float @llvm.{name}.f32(float {x})")),
        }
    }
}
