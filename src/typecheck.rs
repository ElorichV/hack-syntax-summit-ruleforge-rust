use crate::ast::*;
use crate::diagnostic::{closest, Diagnostic, Span};
use std::collections::{BTreeMap, BTreeSet};

const NUMBER: u8 = 1;
const STRING: u8 = 2;
const BOOL: u8 = 4;
const LIST: u8 = 8;
const SCALAR: u8 = NUMBER | STRING | BOOL;
const ANY: u8 = SCALAR | LIST;

#[derive(Clone, Copy)]
enum Shape {
    Concrete(u8),
    Inferred(usize),
}

pub fn check(program: &Program) -> Result<(), Diagnostic> {
    let mut fields = BTreeMap::new();
    if let Some(schema) = &program.schema {
        for field in &schema.fields {
            if fields.insert(field.path.as_str(), field.ty).is_some() {
                return Err(Diagnostic::new(
                    "T001",
                    field.span,
                    format!("duplicate schema field '{}'", field.path),
                    "Declare this field once.",
                ));
            }
        }
    }
    let mut checker = Checker {
        schema: program.schema.as_ref().map(|_| fields),
        indices: BTreeMap::new(),
        classes: Vec::new(),
    };
    let mut names = BTreeSet::new();
    for rule in &program.rules {
        if !names.insert(&rule.name) {
            return Err(Diagnostic::new(
                "T002",
                rule.span,
                format!("duplicate rule '{}'", rule.name),
                "Give each rule a unique name.",
            ));
        }
        let shape = checker.expr(&rule.condition)?;
        checker.narrow(shape, BOOL, rule.condition.span, "a 'when' condition")?;
        for part in &rule.template {
            if let TemplatePart::Field(path, span) = part {
                checker.field(path, *span)?;
            }
        }
    }
    Ok(())
}

struct Class {
    parent: usize,
    domain: u8,
}

struct Checker<'a> {
    schema: Option<BTreeMap<&'a str, Type>>,
    indices: BTreeMap<&'a str, usize>,
    classes: Vec<Class>,
}

impl<'a> Checker<'a> {
    fn field(&mut self, path: &'a str, span: Span) -> Result<Shape, Diagnostic> {
        if let Some(schema) = &self.schema {
            let ty = schema.get(path).ok_or_else(|| {
                Diagnostic::new(
                    "T003",
                    span,
                    format!("unknown schema field '{path}'"),
                    closest(path, schema.keys().copied()).map_or_else(
                        || "Declare this path in the schema or use an existing field.".to_owned(),
                        |candidate| format!("Did you mean '{candidate}'?"),
                    ),
                )
            })?;
            return Ok(Shape::Concrete(match ty {
                Type::Number => NUMBER,
                Type::String => STRING,
                Type::Bool => BOOL,
                Type::Any => ANY,
            }));
        }
        let index = *self.indices.entry(path).or_insert_with(|| {
            let index = self.classes.len();
            self.classes.push(Class {
                parent: index,
                domain: ANY,
            });
            index
        });
        Ok(Shape::Inferred(index))
    }

    fn root(&mut self, index: usize) -> usize {
        let mut root = index;
        while self.classes[root].parent != root {
            root = self.classes[root].parent;
        }
        let mut child = index;
        while child != root {
            let parent = self.classes[child].parent;
            self.classes[child].parent = root;
            child = parent;
        }
        root
    }

    fn domain(&mut self, shape: Shape) -> u8 {
        match shape {
            Shape::Concrete(domain) => domain,
            Shape::Inferred(index) => {
                let root = self.root(index);
                self.classes[root].domain
            }
        }
    }

    fn narrow(
        &mut self,
        shape: Shape,
        allowed: u8,
        span: Span,
        context: &str,
    ) -> Result<(), Diagnostic> {
        let actual = self.domain(shape);
        let common = actual & allowed;
        if common == 0 {
            return Err(Diagnostic::new(
                "T004",
                span,
                format!(
                    "{context} requires {}; found {}",
                    describe(allowed),
                    describe(actual)
                ),
                format!(
                    "Use an expression of type {} or correct the field declaration.",
                    describe(allowed)
                ),
            ));
        }
        if let Shape::Inferred(index) = shape {
            let root = self.root(index);
            self.classes[root].domain = common;
        }
        Ok(())
    }

    fn compatible(
        &mut self,
        left: Shape,
        right: Shape,
        allowed: u8,
        span: Span,
        context: &str,
    ) -> Result<(), Diagnostic> {
        self.narrow(left, allowed, span, context)?;
        self.narrow(right, allowed, span, context)?;
        let common = self.domain(left) & self.domain(right) & allowed;
        if common == 0 {
            return Err(Diagnostic::new(
                "T004",
                span,
                format!("{context} has incompatible operand types"),
                "Use operands of the same type.",
            ));
        }
        self.narrow(left, common, span, context)?;
        self.narrow(right, common, span, context)?;
        if let (Shape::Inferred(a), Shape::Inferred(b)) = (left, right) {
            let a = self.root(a);
            let b = self.root(b);
            self.classes[b].parent = a;
        }
        Ok(())
    }

    fn expr(&mut self, expr: &'a Expr) -> Result<Shape, Diagnostic> {
        Ok(Shape::Concrete(match &expr.kind {
            ExprKind::Number(_) => NUMBER,
            ExprKind::String(_) => STRING,
            ExprKind::Bool(_) => BOOL,
            ExprKind::List(items) => {
                for item in items {
                    self.expr(item)?;
                }
                LIST
            }
            ExprKind::Field(path) => return self.field(path, expr.span),
            ExprKind::Unary(op, value) => {
                let shape = self.expr(value)?;
                let (expected, label) = match op {
                    UnaryOp::Not => (BOOL, "'not'"),
                    UnaryOp::Neg => (NUMBER, "unary '-'"),
                };
                self.narrow(shape, expected, value.span, label)?;
                expected
            }
            ExprKind::Binary(op, left, right) => {
                let lhs = self.expr(left)?;
                let rhs = if *op == BinOp::In && matches!(right.kind, ExprKind::List(_)) {
                    Shape::Concrete(LIST)
                } else {
                    self.expr(right)?
                };
                use BinOp::*;
                match op {
                    Add | Sub | Mul | Div => {
                        self.narrow(lhs, NUMBER, left.span, "arithmetic")?;
                        self.narrow(rhs, NUMBER, right.span, "arithmetic")?;
                        NUMBER
                    }
                    And | Or => {
                        self.narrow(lhs, BOOL, left.span, "a logical operator")?;
                        self.narrow(rhs, BOOL, right.span, "a logical operator")?;
                        BOOL
                    }
                    Contains => {
                        self.narrow(lhs, STRING, left.span, "'contains'")?;
                        self.narrow(rhs, STRING, right.span, "'contains'")?;
                        BOOL
                    }
                    In => {
                        self.narrow(lhs, SCALAR, left.span, "'in' left operand")?;
                        self.narrow(rhs, LIST, right.span, "'in' right operand")?;
                        if let ExprKind::List(items) = &right.kind {
                            for item in items {
                                let shape = self.expr(item)?;
                                self.compatible(lhs, shape, SCALAR, item.span, "'in'")?;
                            }
                        }
                        BOOL
                    }
                    Eq | Ne | Lt | Le | Gt | Ge => {
                        let allowed = if matches!(op, Eq | Ne) {
                            SCALAR
                        } else {
                            NUMBER | STRING
                        };
                        self.compatible(lhs, rhs, allowed, expr.span, "comparison")?;
                        BOOL
                    }
                }
            }
        }))
    }
}

fn describe(domain: u8) -> String {
    [
        (NUMBER, "number"),
        (STRING, "string"),
        (BOOL, "bool"),
        (LIST, "list"),
    ]
    .into_iter()
    .filter_map(|(mask, name)| (domain & mask != 0).then_some(name))
    .collect::<Vec<_>>()
    .join(" or ")
}
