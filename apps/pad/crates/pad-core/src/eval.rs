use crate::{
    DisplayValue, Function, Range, UserFunction, Value, builtin, matrix, ops, unit_expr,
    value::{error, numeric, take_result, unit_result},
};
use num_complex::Complex64;
use pad_parse::{BinOp, Binder, Expr, Name, Rhs, Source, Stmt, Target, UnOp, UnitExpr};
use pad_units::{Meta, Unit, UnitTable, convert, from_unit};
use std::{rc::Rc, sync::Arc};

/// [사용자 2026-11-04] 본문에 들어간 사용자 함수 호출 수. 2,001번째 호출은 오류 값이다.
pub const MAX_CALL_DEPTH: usize = 2_000;

/// 수치 함수(root·integrate·derivative·gradient)의 콜백이 겹쳐 들어갈 수 있는 깊이. `[사용자 2026-11-09]` 값 — 겹침마다 평가 기계가 하나씩 쌓인다.
const MAX_NEST: usize = 16;

fn nest_error() -> Value {
    error("call_depth", format!("수치 함수 안의 수치 함수 겹침 상한 {MAX_NEST}을 넘었습니다"))
}

/// 함수 값 하나를 인수로 부른다(수치 함수의 콜백, [`Work::apply`]). 새 기계 하나가 호출 하나를 평가한다.
pub(crate) fn apply(work: &crate::value::Work<'_>, f: &Function, args: Vec<Value>) -> Value {
    let Some(units) = work.units() else {
        return error("unsupported", "이 자리에서는 사용자 함수를 부를 수 없습니다");
    };
    if work.nest() >= MAX_NEST {
        return nest_error();
    }
    let mut m = Machine::new(work.env(), units, work.nest() + 1);
    let n = args.len();
    m.values.extend(args.into_iter().map(Evaluation::from));
    m.tasks.push(Task::Call(f.clone(), n, Context::default()));
    m.run().value
}

/// 섹션·정의 저장은 호출자가 맡는다. Name 조각 경계 전체로 조회해야 한다.
/// 함수 인자 외의 이름은 이 환경에서 해소한다(호출자의 지역 변수는 새지 않는다).
pub trait Environment {
    /// 문서 병렬 평가에 공유해도 되는 환경. 스레드 공유를 약속하지 않은 환경은 순차 평가한다.
    /// 반환한 환경은 self와 같은 조회·취소 의미를 제공해야 한다.
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        None
    }

    fn cancelled(&self) -> bool {
        false
    }
    /// 묶인 셀렉터 엔진(design-plan 5.1). 없으면 셀렉터 영역은 `unsupported`.
    fn selector(&self) -> Option<&dyn crate::SelectorEngine> {
        None
    }
    /// 묶인 기호 엔진(design-plan 4절). 없으면 `->` 영역은 `unsupported` + 설치 안내.
    fn symbolic(&self) -> Option<&dyn crate::SymbolicEngine> {
        None
    }
    /// 문서의 코드 영역(program)을 실행해도 되는가. 신뢰하지 않은 문서의 호스트가 false 를 준다 — 그러면 program 영역과 그 함수 호출은 `unsupported`.
    fn code_allowed(&self) -> bool {
        true
    }
    /// 묶인 Python 사용자 함수 엔진(`py_call`, W9-2 UF1). 없으면 `py_call` 은 `unsupported`. 신뢰하지 않은 문서는 [`Self::code_allowed`] 가 먼저 막는다.
    fn userfunc(&self) -> Option<&dyn crate::UserFuncEngine> {
        None
    }
    fn lookup(&self, name: &Name) -> Option<Value>;
    /// 호스트가 읽어 넣은 파일(`readcsv` 등, W7-6). 안 읽어 줬으면 None — 호출은 '읽지 못함' 오류 값이다. 엔진의 영역 환경이 채운다.
    fn file(&self, _kind: crate::files::FileKind, _path: &str) -> Option<Arc<crate::files::LoadedFile>> {
        None
    }
    /// 파일 쓰기 함수(`writecsv` 등): 쓸 것을 남기기만 한다(파일을 쓰지 않는다). 이미 승인받아 쓴 내용이면 Ok, 아니면 승인 필요 오류 글.
    fn file_write(&self, _kind: crate::files::FileKind, _path: &str, _data: crate::files::FileValue) -> Result<(), String> {
        Err("이 환경은 파일 쓰기를 지원하지 않습니다".into())
    }
    /// 호스트 함수 호출(프로그램 영역 함수, P3-R1): `Function::Builtin("program:이름")` 값을 부르면 평가기가 묻는다. 모르는 이름이면 None.
    fn host_call(&self, _name: &str, _args: &[Value]) -> Option<Value> {
        None
    }
    fn function(&self, _name: &Name) -> Option<Arc<UserFunction>> {
        None
    }
}

impl Environment for () {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }

    fn lookup(&self, _name: &Name) -> Option<Value> {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evaluation {
    pub value: Value,
    pub display: Option<DisplayValue>,
    /// 대입값 보이기를 켠 영역의 대입값 줄(steps.rs). 평가기는 채우지 않고 영역 평가(recompute.rs)가 채운다.
    pub steps: Option<String>,
    /// 셀렉터 영역이 엔진에 보낸 도구 단위 입력 JSON — 3D 도식(화면 전용)이 읽는다. 값이 아니라 수식에서 읽히지 않는다. 평가기는 채우지 않고 셀렉터 평가(selector.rs)가 채운다.
    pub scene_inputs: Option<Arc<str>>,
    /// 셀렉터 영역이 작업대 상태를 엔진에 보냈다면 그 요청 JSON(`{"v":1,"facets":[…],"checks":[…]}`, 식은 도구 단위 숫자로 평가된 것). 화면 전용이고 값이 아니라 수식에서 읽히지 않는다. 작업대 상태가 없는 영역·도구는 None.
    pub workbench: Option<Arc<str>>,
    /// 표 열 마디의 칸별 결과(행 순서), 표 영역의 열별 결과(열 순서). 값이 아니라 화면 전용이며 수식에서 읽히지 않는다(`regions::table`).
    pub cells: Option<Arc<[Evaluation]>>,
}

impl From<Value> for Evaluation {
    fn from(value: Value) -> Self {
        Self {
            value,
            display: None,
            steps: None,
            scene_inputs: None,
            workbench: None,
            cells: None,
        }
    }
}

/// AST 하나의 평가. 정의 문장은 저장 없이 오른쪽 값(함수 정의는 Function)을 반환한다.
/// 문서 변경이 필요한 인덱스 대입·clear·unit 정의 및 기호 평가는 unsupported다.
pub fn evaluate(source: &Source, env: &dyn Environment, units: &UnitTable) -> Evaluation {
    let mut machine = Machine::new(env, units, 0);
    let ctx = Context::default();
    let scheduled = match source {
        Source::Fragment(e) => machine.schedule(e, ctx),
        Source::Statement(Stmt::Eval { expr, unit }) => {
            if let Some(unit) = unit {
                if let Err(e) = unit_expr::validate(unit, 1) {
                    return e.into();
                }
                machine.tasks.push(Task::Convert(unit.clone(), ctx.clone()));
            }
            machine.schedule(expr, ctx)
        }
        Source::Statement(Stmt::Def {
            target: Target::Func(_, params),
            rhs,
            show,
        }) => {
            if params
                .iter()
                .enumerate()
                .any(|(i, p)| params[..i].contains(p))
            {
                return error("invalid_function", "함수 매개변수 이름이 중복됩니다").into();
            }
            if let Err(e) = validate_rhs(rhs) {
                return e.into();
            }
            if matches!(show, Some(Some(_))) {
                return error("type_error", "함수 정의에 표시 단위를 붙일 수 없습니다").into();
            }
            return Value::Function(Function::User(Arc::new(UserFunction {
                params: params.clone(),
                body: rhs.clone(),
            })))
            .into();
        }
        Source::Statement(Stmt::Def {
            target: Target::Name(_),
            rhs,
            show,
        })
        | Source::Statement(Stmt::Global { rhs, show, .. }) => {
            if let Some(Some(unit)) = show {
                if let Err(e) = unit_expr::validate(unit, 1) {
                    return e.into();
                }
                machine.tasks.push(Task::Convert(unit.clone(), ctx.clone()));
            }
            machine.schedule_rhs(rhs, ctx)
        }
        Source::Statement(stmt @ Stmt::Symbolic { .. }) => return crate::symbolic::evaluate(stmt, env, units),
        _ => {
            return error(
                "unsupported",
                "이 문장은 문서 계층 또는 후속 단계에서 처리합니다",
            )
            .into();
        }
    };
    if let Err(e) = scheduled {
        return e.into();
    }
    machine.run()
}

pub fn evaluate_expr(expr: &Expr, env: &dyn Environment, units: &UnitTable) -> Value {
    let mut machine = Machine::new(env, units, 0);
    if let Err(e) = machine.schedule(expr, Context::default()) {
        return e;
    }
    machine.run().value
}

#[derive(Clone, Default)]
struct Context {
    locals: Rc<Vec<(Name, Value)>>,
    calls: usize,
}

impl Context {
    fn bind(&self, name: Name, value: Value) -> Self {
        let mut locals = (*self.locals).clone();
        locals.push((name, value));
        Self {
            locals: Rc::new(locals),
            calls: self.calls,
        }
    }
}

enum Task {
    Eval(Expr, Context),
    Unary(UnOp),
    Binary(BinOp),
    UnitRight(Unit),
    Factorial,
    Matrix(usize, usize),
    Field(Name),
    Index(usize, Context),
    Convert(UnitExpr, Context),
    Invoke(Vec<Expr>, Context),
    Call(Function, usize, Context),
    Try(Expr, Context),
    IsError,
    Choose(Expr, Expr, Context),
    Range(bool),
    StartFold(Binder, Expr, Name, usize, Context),
    /// 식 본문 수치 함수(F2): 본문·묶을 변수·뒤따르는 값 개수.
    Calc(builtin::CalcForm, Expr, Vec<Name>, usize, Context),
    Fold(Fold),
    FoldNext(Fold),
}

struct Fold {
    kind: Binder,
    body: Expr,
    name: Name,
    range: Range,
    index: u64,
    acc: Option<Value>,
    ctx: Context,
}

struct Machine<'a> {
    env: &'a dyn Environment,
    work: crate::value::Work<'a>,
    units: &'a UnitTable,
    tasks: Vec<Task>,
    values: Vec<Evaluation>,
}

impl<'a> Machine<'a> {
    fn new(env: &'a dyn Environment, units: &'a UnitTable, nest: usize) -> Self {
        Self {
            env,
            work: crate::value::Work::new(env).with_units(units, nest),
            units,
            tasks: Vec::new(),
            values: Vec::new(),
        }
    }

    /// 수치 콜백(F2): 본문을 변수 묶음 아래에서 새 기계로 평가한다. 겹침 깊이는 `MAX_NEST` 로 막는다.
    fn eval_bound(&self, body: &Expr, vars: &[Name], xs: &[Value], ctx: &Context) -> Value {
        if self.work.nest() >= MAX_NEST {
            return nest_error();
        }
        let mut m = Machine::new(self.env, self.units, self.work.nest() + 1);
        let mut ctx = ctx.clone();
        for (n, x) in vars.iter().zip(xs) {
            ctx = ctx.bind(n.clone(), x.clone());
        }
        match m.schedule(body, ctx) {
            Ok(()) => m.run().value,
            Err(e) => e,
        }
    }

    /// 식 본문 수치 함수: 첫 인수는 본문, 이어 변수 이름(기울기는 이름들), 나머지는 값으로 평가해 `Task::Calc` 에 넘긴다.
    fn start_calc(&mut self, form: builtin::CalcForm, mut args: Vec<Expr>, ctx: Context) -> Result<(), Value> {
        let body = args.remove(0);
        let take = if form == builtin::CalcForm::Gradient { args.len() } else { 1 };
        let mut vars = Vec::with_capacity(take);
        for a in args.drain(..take) {
            let Expr::Ident(n) = a else {
                return Err(error("type_error", "묶을 변수는 이름이어야 합니다"));
            };
            vars.push(n);
        }
        // 기울기의 점은 변수의 현재 값이다.
        let vals = if form == builtin::CalcForm::Gradient { vars.iter().cloned().map(Expr::Ident).collect() } else { args };
        self.tasks.push(Task::Calc(form, body, vars, vals.len(), ctx.clone()));
        self.args(vals, &ctx)
    }

    fn schedule(&mut self, e: &Expr, ctx: Context) -> Result<(), Value> {
        validate(e)?;
        self.tasks.push(Task::Eval(e.clone(), ctx));
        Ok(())
    }

    fn schedule_rhs(&mut self, rhs: &Rhs, ctx: Context) -> Result<(), Value> {
        validate_rhs(rhs)?;
        match rhs {
            Rhs::Expr(e) => self.tasks.push(Task::Eval(e.clone(), ctx)),
            Rhs::Range { start, next, end } => {
                self.tasks.push(Task::Range(next.is_some()));
                self.tasks.push(Task::Eval(end.clone(), ctx.clone()));
                if let Some(next) = next {
                    self.tasks.push(Task::Eval(next.clone(), ctx.clone()));
                }
                self.tasks.push(Task::Eval(start.clone(), ctx));
            }
        }
        Ok(())
    }

    fn user(&self, n: &Name, ctx: &Context) -> Option<Value> {
        ctx.locals
            .iter()
            .rev()
            .find(|(name, _)| name == n)
            .map(|(_, v)| v.clone())
            .or_else(|| self.env.lookup(n))
            .or_else(|| {
                self.env
                    .function(n)
                    .map(|f| Value::Function(Function::User(f)))
            })
    }

    fn name(&self, n: &Name, ctx: &Context) -> Value {
        if let Some(v) = self.user(n, ctx) {
            return v.checked(&self.work);
        }
        let text = n.to_string();
        match text.as_str() {
            "π" => Value::number(std::f64::consts::PI),
            "e" => Value::number(std::f64::consts::E),
            // PTC Mathcad Prime 12, Built-In Constants and Variables, System Variables.
            // https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/built-in_constants_and_variables.html
            "TOL" | "CTOL" => Value::number(0.001),
            "ORIGIN" => Value::number(0.0),
            _ => {
                match self.units.lookup(n) {
                    Ok(unit) => return attach(1.0, unit),
                    // 지원 화폐인데 문서 환율표에 없다: 정의 안 된 이름이 아니라 환율 없음이다(조용히 1 로 치지 않는다).
                    Err(e @ pad_units::UnitError::MissingRate(_)) => return error("missing_rate", e.to_string()),
                    Err(_) => {}
                }
                if builtin::known(&text) {
                    return Value::Function(Function::Builtin(text));
                }
                error("undefined_name", format!("정의되지 않은 이름: {n}"))
            }
        }
    }

    fn pop(&mut self) -> Result<Evaluation, Value> {
        self.values
            .pop()
            .ok_or_else(|| error("invalid_ast", "평가 피연산자가 없습니다"))
    }

    /// 값만 꺼낸다. 표시 환산(`to`)이 붙은 값이면 오류 — 값을 다시 계산에 쓰는 자리에서는 표시 환산이 조용히 버려지기 때문이다.
    fn pop_value(&mut self) -> Result<Value, Value> {
        plain(self.pop()?)
    }

    fn pop_many(&mut self, n: usize) -> Result<Vec<Value>, Value> {
        let split = self
            .values
            .len()
            .checked_sub(n)
            .ok_or_else(|| error("invalid_ast", "평가 인자가 부족합니다"))?;
        let mut out = crate::value::buffer(n)?;
        let mut shown = false;
        out.extend(self.values.drain(split..).map(|r| {
            shown |= r.display.is_some();
            r.value
        }));
        if shown {
            return Err(misplaced_to());
        }
        Ok(out)
    }

    fn args(&mut self, args: Vec<Expr>, ctx: &Context) -> Result<(), Value> {
        if args.len() > crate::MAX_ELEMENTS {
            return Err(crate::value::resource_limit());
        }
        self.tasks
            .try_reserve(args.len())
            .map_err(|_| crate::value::resource_limit())?;
        self.values
            .try_reserve(args.len())
            .map_err(|_| crate::value::resource_limit())?;
        for arg in args.into_iter().rev() {
            self.tasks.push(Task::Eval(arg, ctx.clone()));
        }
        Ok(())
    }

    fn run(mut self) -> Evaluation {
        while let Some(task) = self.tasks.pop() {
            if let Err(e) = self.work.tick() {
                return e.into();
            }
            if let Err(e) = self.step(task) {
                self.values.push(e.into());
            }
        }
        match (self.values.pop(), self.values.is_empty()) {
            (Some(value), true) => value,
            _ => error("invalid_ast", "평가 결과 수가 올바르지 않습니다").into(),
        }
    }

    fn step(&mut self, task: Task) -> Result<(), Value> {
        match task {
            Task::Eval(e, ctx) => self.expr(e, ctx)?,
            Task::Unary(op) => {
                let v = self.pop_value()?;
                self.values.push(ops::unary(&self.work, op, v).into());
            }
            Task::Binary(op) => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.values
                    .push(ops::binary(&self.work, op, plain(a)?, plain(b)?).into());
            }
            Task::UnitRight(unit) => {
                let a = self.pop_value()?;
                let value = match a.real() {
                    _ if unit.affine != pad_units::Affine::AbsTemp => ops::binary(
                        &self.work,
                        BinOp::Mul(Default::default()),
                        a,
                        attach(1.0, &unit),
                    ),
                    Ok((v, m)) if m.dim.is_dimensionless() => attach(v, &unit),
                    _ => ops::binary(
                        &self.work,
                        BinOp::Mul(Default::default()),
                        a,
                        attach(1.0, &unit),
                    ),
                };
                self.values.push(value.into());
            }
            Task::Factorial => {
                let v = self.pop_value()?;
                self.values.push(ops::factorial(v).into());
            }
            Task::Matrix(rows, cols) => {
                let size = rows
                    .checked_mul(cols)
                    .ok_or_else(|| error("shape_error", "행렬 크기가 너무 큽니다"))?;
                let items = self.pop_many(size)?;
                self.values
                    .push(matrix::literal(&self.work, rows, cols, items).into());
            }
            Task::Field(key) => {
                let v = self.pop_value()?;
                let value = match v {
                    Value::Record { fields, validity } => fields
                        .get(&key.to_string())
                        .cloned()
                        .map(|v| matrix::inherit(v, validity))
                        .ok_or_else(|| error("missing_field", format!("없는 필드: {key}")))?,
                    Value::Error { .. } => v,
                    _ => return Err(error("type_error", "Record에만 필드 접근을 쓸 수 있습니다")),
                };
                self.values.push(value.checked(&self.work).into());
            }
            Task::Index(n, ctx) => {
                let (indices, a) = (self.pop_many(n), self.pop_value());
                let (indices, a) = (indices?, a?);
                let origin = self.name(&simple_name("ORIGIN"), &ctx).real_number()?;
                self.values.push(
                    matrix::index(&self.work, &a, &indices, origin)
                        .checked(&self.work)
                        .into(),
                );
            }
            Task::Convert(u, ctx) => {
                let value = self.pop()?.value;
                if value.is_error() {
                    return Err(value);
                }
                let unit = unit_expr::resolve_with(&u, self.units, &|n| self.user(n, &ctx))?;
                let display = display(&self.work, &value, &unit)?;
                self.values.push(Evaluation {
                    value,
                    display: Some(DisplayValue {
                        numeric: display,
                        unit_text: unit_expr::text(&u),
                    }),
                    steps: None,
                    scene_inputs: None,
                    workbench: None,
                    cells: None,
                });
            }
            Task::Invoke(args, ctx) => {
                let f = self.pop_value()?;
                if f.is_error() {
                    return Err(f);
                }
                let Value::Function(f) = f else {
                    return Err(error("type_error", "호출 대상이 함수가 아닙니다"));
                };
                if let Function::Builtin(name) = &f {
                    if let Some(form) = builtin::calc_form(name, &args) {
                        return self.start_calc(form, args, ctx);
                    }
                    match (name.as_str(), args.as_slice()) {
                        ("Try", [expr, alt]) => {
                            self.tasks.push(Task::Try(alt.clone(), ctx.clone()));
                            self.tasks.push(Task::Eval(expr.clone(), ctx));
                            return Ok(());
                        }
                        ("IsError", [expr]) => {
                            self.tasks.push(Task::IsError);
                            self.tasks.push(Task::Eval(expr.clone(), ctx));
                            return Ok(());
                        }
                        ("if", [c, a, b]) => {
                            self.tasks
                                .push(Task::Choose(a.clone(), b.clone(), ctx.clone()));
                            self.tasks.push(Task::Eval(c.clone(), ctx));
                            return Ok(());
                        }
                        ("Try" | "IsError" | "if", _) => {
                            return Err(error("arity_error", "특수 형식의 인자 수가 다릅니다"));
                        }
                        _ => {}
                    }
                }
                self.tasks.push(Task::Call(f, args.len(), ctx.clone()));
                self.args(args, &ctx)?;
            }
            Task::Call(f, n, ctx) => {
                let args = self.pop_many(n)?;
                match f {
                    Function::Builtin(name) if name.starts_with(crate::regions::program::HOST_PREFIX) => {
                        let called = self.env.host_call(&name, &args);
                        self.values.push(called.unwrap_or_else(|| error("unsupported", "이 자리에서는 프로그램 함수를 부를 수 없습니다")).into());
                    }
                    Function::Builtin(name) => {
                        let origin = self.name(&simple_name("ORIGIN"), &ctx);
                        self.values
                            .push(builtin::call(&self.work, &name, &args, &origin).into());
                    }
                    Function::User(f) => {
                        if args.len() != f.params.len() {
                            return Err(error("arity_error", "사용자 함수의 인자 수가 다릅니다"));
                        }
                        if ctx.calls >= MAX_CALL_DEPTH {
                            return Err(error(
                                "call_depth",
                                "사용자 함수 호출 깊이 상한 2,000을 넘었습니다",
                            ));
                        }
                        if f.params
                            .iter()
                            .enumerate()
                            .any(|(i, p)| f.params[..i].contains(p))
                        {
                            return Err(error(
                                "invalid_function",
                                "함수 매개변수 이름이 중복됩니다",
                            ));
                        }
                        let locals = f.params.iter().cloned().zip(args).collect();
                        self.schedule_rhs(
                            &f.body,
                            Context {
                                locals: Rc::new(locals),
                                calls: ctx.calls + 1,
                            },
                        )?;
                    }
                }
            }
            Task::Try(alt, ctx) => {
                let result = self.pop()?;
                if result.value.is_error() {
                    self.tasks.push(Task::Eval(alt, ctx));
                } else {
                    self.values.push(result);
                }
            }
            Task::IsError => {
                let v = self.pop_value()?;
                self.values.push(Value::Bool(v.is_error()).into());
            }
            Task::Choose(a, b, ctx) => {
                let condition = self.pop_value()?.truth()?;
                self.tasks
                    .push(Task::Eval(if condition { a } else { b }, ctx));
            }
            Task::Range(next) => {
                let items = self.pop_many(if next { 3 } else { 2 })?;
                let range = range(&items)?;
                self.values.push(Value::Range(range).into());
            }
            Task::StartFold(kind, body, name, n, ctx) => {
                let bounds = self.pop_many(n)?;
                let range = match bounds.as_slice() {
                    [Value::Range(r)] => r.clone(),
                    [a, b] => range(&[a.clone(), b.clone()])?,
                    [e] if e.is_error() => return Err(e.clone()),
                    _ => {
                        return Err(error(
                            "type_error",
                            "합·곱에는 범위 이름 또는 시작·끝이 필요합니다",
                        ));
                    }
                };
                self.tasks.push(Task::Fold(Fold {
                    kind,
                    body,
                    name,
                    range,
                    index: 0,
                    acc: None,
                    ctx,
                }));
            }
            Task::Calc(form, body, vars, n, ctx) => {
                let vals = self.pop_many(n)?;
                let f = |xs: &[Value]| self.eval_bound(&body, &vars, xs, &ctx);
                let v = builtin::calc_run(&self.work, form, &f, &vals)?;
                self.values.push(v.into());
            }
            Task::Fold(fold) => match fold.range.at(fold.index)? {
                None => self.values.push(
                    fold.acc
                        .unwrap_or_else(|| {
                            Value::number(if fold.kind == Binder::Sum { 0.0 } else { 1.0 })
                        })
                        .into(),
                ),
                Some(v) => {
                    let ctx = fold.ctx.bind(fold.name.clone(), Value::number(v));
                    let body = fold.body.clone();
                    self.tasks.push(Task::FoldNext(fold));
                    self.tasks.push(Task::Eval(body, ctx));
                }
            },
            Task::FoldNext(mut fold) => {
                let item = self.pop_value()?;
                item.ready()?;
                fold.acc = Some(match fold.acc {
                    None if fold.kind == Binder::Sum => item,
                    None => ops::binary(
                        &self.work,
                        BinOp::Mul(Default::default()),
                        Value::number(1.0),
                        item,
                    ),
                    Some(a) => ops::binary(
                        &self.work,
                        if fold.kind == Binder::Sum {
                            BinOp::Add
                        } else {
                            BinOp::Mul(Default::default())
                        },
                        a,
                        item,
                    ),
                });
                if let Some(a) = &fold.acc {
                    a.ready()?;
                }
                fold.index = fold
                    .index
                    .checked_add(1)
                    .ok_or_else(|| error("invalid_range", "범위 순번을 넘었습니다"))?;
                self.tasks.push(Task::Fold(fold));
            }
        }
        Ok(())
    }

    fn expr(&mut self, e: Expr, ctx: Context) -> Result<(), Value> {
        if matches!(e, Expr::Binary(BinOp::Mul(_) | BinOp::Div, ..)) {
            return self.product(e, ctx);
        }
        if let Some(unit) = self.literal_unit(&e, &ctx)? {
            self.values.push(attach(1.0, &unit).into());
            return Ok(());
        }
        match e {
            Expr::Num(n) => self.values.push(Value::number(number(&n)?).into()),
            Expr::Imag(n, _) => self
                .values
                .push(numeric(Complex64::new(0.0, number(&n)?), Meta::default()).into()),
            Expr::Str(s) => self.values.push(Value::Str(s.into()).into()),
            Expr::Ident(n) => self.values.push(self.name(&n, &ctx).into()),
            Expr::Special(s) => self
                .values
                .push(attach(1.0, unit_result(self.units.lookup(&s))?).into()),
            Expr::Inf => {
                return Err(error(
                    "non_finite",
                    "무한대는 P1의 유한 수치 계산에 쓸 수 없습니다",
                ));
            }
            Expr::Paren(e) => self.tasks.push(Task::Eval(*e, ctx)),
            Expr::Unary(op, e) => {
                self.tasks.push(Task::Unary(op));
                self.tasks.push(Task::Eval(*e, ctx));
            }
            Expr::Binary(op, a, b) => {
                self.tasks.push(Task::Binary(op));
                self.tasks.push(Task::Eval(*b, ctx.clone()));
                self.tasks.push(Task::Eval(*a, ctx));
            }
            Expr::Fact(e) => {
                self.tasks.push(Task::Factorial);
                self.tasks.push(Task::Eval(*e, ctx));
            }
            Expr::Matrix(rows) => {
                let r = rows.len();
                let c = rows.first().map_or(0, Vec::len);
                if r == 0 || c == 0 || rows.iter().any(|row| row.len() != c) {
                    return Err(error("shape_error", "행렬의 각 행 길이는 같아야 합니다"));
                }
                let mut flat = crate::value::buffer(
                    r.checked_mul(c).ok_or_else(crate::value::resource_limit)?,
                )?;
                flat.extend(rows.into_iter().flatten());
                self.tasks.push(Task::Matrix(r, c));
                self.args(flat, &ctx)?;
            }
            Expr::Field(e, key) => {
                self.tasks.push(Task::Field(key));
                self.tasks.push(Task::Eval(*e, ctx));
            }
            Expr::Index(e, args) => {
                self.tasks.push(Task::Index(args.len(), ctx.clone()));
                self.args(args, &ctx)?;
                self.tasks.push(Task::Eval(*e, ctx));
            }
            Expr::Conv(e, u) => {
                self.tasks.push(Task::Convert(u, ctx.clone()));
                self.tasks.push(Task::Eval(*e, ctx));
            }
            Expr::Call(e, args) => {
                self.tasks.push(Task::Invoke(args, ctx.clone()));
                // min은 분 단위이기도 하다. 호출 자리에서는 사용자 정의 다음에 함수를 고른다.
                let mut head = &*e;
                while let Expr::Paren(inner) = head {
                    head = inner;
                }
                if let Expr::Ident(n) = head
                    && self.user(n, &ctx).is_none()
                    && builtin::known(&n.to_string())
                {
                    self.values
                        .push(Value::Function(Function::Builtin(n.to_string())).into());
                } else {
                    self.tasks.push(Task::Eval(*e, ctx));
                }
            }
            Expr::Binder(kind, args) => {
                match (kind, args.len()) {
                    (Binder::Integral, 4) => {
                        return self.start_calc(builtin::CalcForm::Integrate, args, ctx);
                    }
                    (Binder::Integral, _) => {
                        return Err(error("unsupported", "부정적분은 기호 계산에서 지원합니다(정적분은 한계를 함께 쓰세요)"));
                    }
                    (Binder::Limit, _) => {
                        return Err(error("unsupported", "극한은 기호 계산에서 지원합니다"));
                    }
                    _ => {}
                }
                match args.as_slice() {
                    [body, Expr::Ident(name)] => {
                        self.tasks.push(Task::StartFold(
                            kind,
                            body.clone(),
                            name.clone(),
                            1,
                            ctx.clone(),
                        ));
                        self.tasks.push(Task::Eval(Expr::Ident(name.clone()), ctx));
                    }
                    [body, Expr::Ident(name), a, b] => {
                        self.tasks.push(Task::StartFold(
                            kind,
                            body.clone(),
                            name.clone(),
                            2,
                            ctx.clone(),
                        ));
                        self.tasks.push(Task::Eval(b.clone(), ctx.clone()));
                        self.tasks.push(Task::Eval(a.clone(), ctx));
                    }
                    _ => {
                        return Err(error(
                            "arity_error",
                            "합·곱의 둘째 인자는 이름이며 인자는 2개 또는 4개입니다",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// 값으로 바꾸기 전에 단위만 접는다. 사용자 값·함수는 단위로 추측하지 않는다.
    fn literal_unit(&self, e: &Expr, ctx: &Context) -> Result<Option<Unit>, Value> {
        let unit = match e {
            Expr::Ident(n) if self.user(n, ctx).is_none() => self.units.lookup(n).ok().cloned(),
            Expr::Special(s) => Some(unit_result(self.units.lookup(s))?.clone()),
            Expr::Paren(e) => return self.literal_unit(e, ctx),
            Expr::Binary(BinOp::Mul(_) | BinOp::Div, a, b) => {
                let (Some(a), Some(b)) = (self.literal_unit(a, ctx)?, self.literal_unit(b, ctx)?)
                else {
                    return Ok(None);
                };
                Some(unit_result(if matches!(e, Expr::Binary(BinOp::Div, ..)) {
                    a.checked_div(&b)
                } else {
                    a.checked_mul(&b)
                })?)
            }
            Expr::Binary(BinOp::Pow, a, b) => {
                let (Some(a), Some(power)) = (self.literal_unit(a, ctx)?, literal_exponent(b)?)
                else {
                    return Ok(None);
                };
                Some(unit_result(a.checked_pow(ops::rational(power)?))?)
            }
            _ => None,
        };
        Ok(unit)
    }

    /// 왼쪽 등뼈를 펴고 곱으로 시작하는 단위 항 연속만 UnitRight 하나로 예약한다.
    fn product(&mut self, mut head: Expr, ctx: Context) -> Result<(), Value> {
        let mut tail = Vec::new();
        while let Expr::Binary(op @ (BinOp::Mul(_) | BinOp::Div), a, b) = head {
            tail.push((op, *b));
            head = *a;
        }
        tail.reverse();
        let mut steps = Vec::new();
        let mut unit = self.literal_unit(&head, &ctx)?;
        let unit_head = unit.is_some();
        if !unit_head {
            steps.push(Task::Eval(head, ctx.clone()));
        }
        for (op, term) in tail {
            let rhs = self.literal_unit(&term, &ctx)?;
            if let (Some(a), Some(b)) = (&unit, &rhs) {
                unit = Some(unit_result(if op == BinOp::Div {
                    a.checked_div(b)
                } else {
                    a.checked_mul(b)
                })?);
                continue;
            }
            if let Some(u) = unit.take() {
                steps.push(Task::UnitRight(u));
            }
            if matches!(op, BinOp::Mul(_)) && rhs.is_some() {
                unit = rhs;
            } else {
                steps.push(Task::Eval(term, ctx.clone()));
                steps.push(Task::Binary(op));
            }
        }
        if let Some(u) = unit {
            steps.push(Task::UnitRight(u));
        }
        if unit_head {
            self.values.push(Value::number(1.0).into());
        }
        self.tasks.extend(steps.into_iter().rev());
        Ok(())
    }
}

fn literal_exponent(e: &Expr) -> Result<Option<f64>, Value> {
    Ok(match e {
        Expr::Num(n) => Some(number(n)?),
        Expr::Paren(e) | Expr::Unary(UnOp::Pos, e) => return literal_exponent(e),
        Expr::Unary(UnOp::Neg, e) => literal_exponent(e)?.map(|n| -n),
        Expr::Binary(BinOp::Div, a, b) => match (literal_exponent(a)?, literal_exponent(b)?) {
            (Some(a), Some(b)) if b != 0.0 => Some(a / b),
            _ => None,
        },
        _ => None,
    })
}

/// 식 중간의 `to`: 환산은 식 맨 끝(또는 `Try`·`if` 가 고른 결과)의 표시에만 쓰이므로 값을 더 계산하는 자리에서는 오류로 알린다.
fn misplaced_to() -> Value {
    error(
        "misplaced_to",
        "`to` 환산은 식 맨 끝에서만 쓸 수 있습니다. 환산한 값을 다시 계산하려면 계산을 마친 식 전체 뒤에 `to 단위` 를 붙이세요",
    )
}

fn plain(e: Evaluation) -> Result<Value, Value> {
    if e.display.is_some() {
        Err(misplaced_to())
    } else {
        Ok(e.value)
    }
}

fn simple_name(text: &str) -> Name {
    Name(vec![pad_parse::Piece {
        sub: false,
        text: text.into(),
    }])
}

pub(crate) fn number(n: &str) -> Result<f64, Value> {
    let radix = if let Some(digits) = n.strip_prefix("0x") {
        Some((digits, 16.0))
    } else if let Some(digits) = n.strip_prefix("0b") {
        Some((digits, 2.0))
    } else {
        n.strip_prefix("0o").map(|digits| (digits, 8.0))
    };
    let out = if let Some((digits, base)) = radix {
        if digits.is_empty() {
            return Err(error("invalid_number", "진법 숫자가 비었습니다"));
        }
        let mut v = 0.0;
        for c in digits.chars() {
            let d = c
                .to_digit(base as u32)
                .ok_or_else(|| error("invalid_number", "진법 숫자가 올바르지 않습니다"))?;
            v = v * base + f64::from(d);
        }
        v
    } else {
        n.parse()
            .map_err(|_| error("invalid_number", "숫자가 올바르지 않습니다"))?
    };
    if !out.is_finite() {
        return Err(error("non_finite", "숫자가 f64의 유한 범위를 넘습니다"));
    }
    if out == 0.0
        && radix.is_none()
        && n.split(['e', 'E'])
            .next()
            .is_some_and(|s| s.chars().any(|c| matches!(c, '1'..='9')))
    {
        return Err(error("non_finite", "숫자 리터럴이 언더플로로 0이 됩니다"));
    }
    Ok(out)
}

fn attach(value: f64, unit: &Unit) -> Value {
    take_result(
        unit_result(from_unit(value, unit)).map(|(v, meta)| numeric(Complex64::new(v, 0.0), meta)),
    )
}

fn range(bounds: &[Value]) -> Result<Range, Value> {
    let (start, step, end) = match bounds {
        [a, b] => (a.real_number()?, 1.0, b.real_number()?),
        [a, next, b] => {
            let start = a.real_number()?;
            (start, next.real_number()? - start, b.real_number()?)
        }
        _ => return Err(error("invalid_range", "범위 경계 수가 다릅니다")),
    };
    let out = Range { start, step, end };
    out.at(0)?;
    Ok(out)
}

fn display(work: &crate::value::Work<'_>, value: &Value, target: &Unit) -> Result<Value, Value> {
    fn scalar(v: Complex64, meta: &Meta, unit: &Unit) -> Result<Complex64, Value> {
        // convert는 입력 단위를 요구한다. 저장된 SI 값에 배율 1인 source를 붙인다.
        let mut source = unit_result(Unit::linear("SI", 1.0, meta.dim.clone()))?;
        source.period = meta.period;
        source.affine = meta.affine;
        let re = unit_result(convert(v.re, &source, unit))?;
        let im = if v.im == 0.0 {
            0.0
        } else {
            if meta.affine == pad_units::Affine::AbsTemp
                || unit.affine == pad_units::Affine::AbsTemp
            {
                return Err(error(
                    "temperature_error",
                    "복소 절대 온도는 표시 환산할 수 없습니다",
                ));
            }
            unit_result(convert(v.im, &source, unit))?
        };
        Ok(Complex64::new(re, im))
    }
    let (out, validity) = match value {
        Value::Quantity { v, meta, validity } => (
            numeric(
                scalar(Complex64::new(*v, 0.0), meta, target)?,
                Meta::default(),
            ),
            *validity,
        ),
        Value::Complex { v, meta, validity } => (
            numeric(scalar(*v, meta, target)?, Meta::default()),
            *validity,
        ),
        Value::Matrix {
            rows,
            cols,
            data,
            meta,
            validity,
        } => {
            if *rows == 0 || *cols == 0 || rows.checked_mul(*cols) != Some(data.len()) {
                return Err(error("shape_error", "행렬 크기와 원소 수가 다릅니다"));
            }
            let mut out = crate::value::buffer(data.len())?;
            for v in data.iter() {
                work.tick()?;
                out.push(scalar(*v, meta, target)?);
            }
            (
                Value::Matrix {
                    rows: *rows,
                    cols: *cols,
                    data: out.into(),
                    meta: Meta::default(),
                    validity: *validity,
                },
                *validity,
            )
        }
        _ => return Err(error("type_error", "수치에만 표시 단위를 붙일 수 있습니다")),
    };
    Ok(matrix::inherit(out, validity))
}

fn validate_rhs(rhs: &Rhs) -> Result<(), Value> {
    match rhs {
        Rhs::Expr(e) => validate(e),
        Rhs::Range { start, next, end } => {
            for e in std::iter::once(start)
                .chain(next.iter())
                .chain(std::iter::once(end))
            {
                validate(e)?;
            }
            Ok(())
        }
    }
}

/// 공개 AST의 깊이도 복제·재귀 전에 검사한다. 사용자 함수 본문도 이 경계를 통과한다.
fn validate(expr: &Expr) -> Result<(), Value> {
    let mut stack = vec![(expr, 1_usize)];
    while let Some((e, depth)) = stack.pop() {
        if depth > pad_parse::MAX_DEPTH {
            return Err(error("depth_limit", "식의 AST 깊이 상한 64를 넘었습니다"));
        }
        let mut push = |e| stack.push((e, depth + 1));
        match e {
            Expr::Paren(e) | Expr::Unary(_, e) | Expr::Fact(e) | Expr::Field(e, _) => push(e),
            Expr::Binary(_, a, b) => {
                push(a);
                push(b);
            }
            Expr::Call(e, args) | Expr::Index(e, args) => {
                push(e);
                for a in args {
                    push(a);
                }
            }
            Expr::Matrix(rows) => {
                if rows
                    .iter()
                    .try_fold(0_usize, |n, row| n.checked_add(row.len()))
                    .is_none_or(|n| n > crate::value::MAX_ELEMENTS)
                {
                    return Err(crate::value::resource_limit());
                }
                for a in rows.iter().flatten() {
                    push(a);
                }
            }
            Expr::Binder(_, args) => {
                for a in args {
                    push(a);
                }
            }
            Expr::Conv(e, u) => {
                push(e);
                unit_expr::validate(u, depth + 1)?;
            }
            Expr::Str(s) if s.len() > crate::value::MAX_STRING_BYTES => {
                return Err(crate::value::resource_limit());
            }
            _ => {}
        }
    }
    Ok(())
}
