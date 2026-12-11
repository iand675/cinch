// Relational metaprogramming row types and the typed crossing between
// relational values (`MetaValue`) and compile-time Cinch values (`Value`)
// (relational metaprogramming specification sections 2.3 and 3.1).
//
// Every table has a Cinch record row type with the table's field names,
// order and column types. A user `meta table T = { ... }` declares the
// ordinary record `T` in its module; every registry table (`meta/*`,
// `compiler/*`, `attr/*`, `snapshot/*`) gets a built-in record named by
// the PascalCase of its path (`meta/calls` is `MetaCalls`). A table row
// crosses into a `meta fn` as a record value of its row type, field by
// name, and a record crosses back the same way. Containers, tuples,
// reflection handles (`Data.Reflect`) and user data convert structurally,
// steered by the Cinch type on the other side of the crossing: the
// `meta fn`'s parameter types on the way in and its result type on the
// way out.

/// The Cinch type of a column descriptor. Enumerated built-in columns hold
/// symbols (`'Data`, `'Function`), and a column the vocabulary cannot
/// describe is the opaque `MetaDyn`.
#[crate::grows_stack]
fn meta_col_ty(col: &crate::meta_tables::MetaColType) -> Ty {
    use crate::known;
    use crate::meta_tables::MetaColType as C;
    let adt = |identity: &str, args: Vec<Ty>| Ty::Adt(identity.to_string().into(), args);
    match col {
        C::Unit => Ty::Unit,
        C::Bool => Ty::Bool,
        C::Int => Ty::Int,
        C::Nat => Ty::Nat,
        C::Char => Ty::Prim(Scalar::Char),
        C::String => adt(known::STRING, Vec::new()),
        C::Bytes => Ty::Bytes,
        C::Symbol | C::Enum(_) => Ty::Sym,
        C::ModulePath => adt(known::MODULE_PATH, Vec::new()),
        C::TypeId => adt(known::TYPE_ID, Vec::new()),
        C::TypeExpr => adt(known::TYPE_EXPR, Vec::new()),
        C::Scheme => adt(known::SCHEME, Vec::new()),
        C::Span => adt(known::SPAN, Vec::new()),
        C::ExpId => adt(known::EXP_ID, Vec::new()),
        C::CoreExprId => adt(known::CORE_EXPR_ID, Vec::new()),
        C::CoreVarId => adt(known::CORE_VAR_ID, Vec::new()),
        C::CoreBlockId => adt(known::CORE_BLOCK_ID, Vec::new()),
        C::AttrArg => adt(known::ATTR_ARG, Vec::new()),
        C::Attr => adt(known::ATTR, Vec::new()),
        C::DeclAst => adt("DeclAst", Vec::new()),
        C::TypeDeclAst => adt("TypeDeclAst", Vec::new()),
        C::InstanceDeclAst => adt("InstanceDeclAst", Vec::new()),
        C::ValueDeclAst => adt("ValueDeclAst", Vec::new()),
        C::ExprAst => adt("ExprAst", Vec::new()),
        C::ExprPattern => adt(known::EXPR_PATTERN, Vec::new()),
        C::ExprTemplate => adt(known::EXPR_TEMPLATE, Vec::new()),
        C::Option(inner) => adt(known::OPTION, vec![meta_col_ty(inner)]),
        C::List(inner) => adt(known::LIST, vec![meta_col_ty(inner)]),
        C::Set(inner) => adt(known::SET, vec![meta_col_ty(inner)]),
        C::Tuple(items) => match items.as_slice() {
            [] => Ty::Unit,
            [only] => meta_col_ty(only),
            _ => Ty::Tuple(items.iter().map(meta_col_ty).collect()),
        },
        C::Named(_) | C::MetaDyn => adt(known::META_DYN, Vec::new()),
    }
}

/// The canonical identity a column type spelling names in the relational
/// vocabulary, for a nullary spelling (`String`, the reflection handles).
fn meta_vocabulary_type(name: &str) -> Option<&'static str> {
    use crate::known;
    Some(match name {
        "String" => known::STRING,
        "ModulePath" => known::MODULE_PATH,
        "TypeId" => known::TYPE_ID,
        "TypeExpr" => known::TYPE_EXPR,
        "Scheme" => known::SCHEME,
        "Span" => known::SPAN,
        "ExpId" => known::EXP_ID,
        "AttrArg" => known::ATTR_ARG,
        "Attr" => known::ATTR,
        "CoreExprId" => known::CORE_EXPR_ID,
        "CoreVarId" => known::CORE_VAR_ID,
        "CoreBlockId" => known::CORE_BLOCK_ID,
        "ExprPattern" => known::EXPR_PATTERN,
        "ExprTemplate" => known::EXPR_TEMPLATE,
        _ => return None,
    })
}

/// The canonical identity and arity of a container spelling in the
/// relational vocabulary (`List a`, `Option a`, `Set a`, `Map k v`).
fn meta_vocabulary_container(name: &str) -> Option<(&'static str, usize)> {
    use crate::known;
    Some(match name {
        "List" => (known::LIST, 1),
        "Option" => (known::OPTION, 1),
        "Set" => (known::SET, 1),
        "Map" => (known::MAP, 2),
        _ => return None,
    })
}

/// The handle constructors whose single field is a `String`.
const TEXT_HANDLES: [&str; 4] = [
    crate::known::MODULE_PATH,
    crate::known::TYPE_ID,
    crate::known::TYPE_EXPR,
    crate::known::SCHEME,
];

/// A handle value: the constructor of each `Data.Reflect` handle shares its
/// type's identity.
fn meta_handle(identity: &str, fields: Vec<Value>) -> Value {
    Value::Adt { ctor: identity.to_string(), tag: 0, fields }
}

fn meta_nat(n: u128) -> Value {
    Value::Big { nat: true, digits: n.to_string() }
}

/// A relational value as the runtime `MetaDyn` constant it stands for:
/// the constructor of its kind, as `meta_dyn_value` builds it for the
/// meta evaluator, with strings in their runtime representation
/// (`string_ctor` over the bytes) so the value reifies to constant code.
#[crate::grows_stack]
fn meta_dyn_constant(v: &crate::meta_tables::MetaValue, string_ctor: &str) -> Value {
    use crate::meta_tables::{MetaData, MetaValue};
    let ctor = |name: &str, tag: usize, fields: Vec<Value>| Value::Adt {
        ctor: format!("data/reflect.{name}"),
        tag,
        fields,
    };
    let string = |s: &str| Value::Adt {
        ctor: string_ctor.to_string(),
        tag: 0,
        fields: vec![Value::Bytes(std::rc::Rc::new(std::cell::RefCell::new(s.as_bytes().to_vec())))],
    };
    let list = |items: Vec<Value>| {
        items.into_iter().rev().fold(
            Value::Adt { ctor: crate::known::LIST_NIL.to_string(), tag: 0, fields: Vec::new() },
            |tail, head| Value::Adt { ctor: crate::known::LIST_CONS.to_string(), tag: 1, fields: vec![head, tail] },
        )
    };
    match v {
        MetaValue::Unit => ctor("DynUnit", 0, Vec::new()),
        MetaValue::Bool(b) => ctor("DynBool", 1, vec![Value::Bool(*b)]),
        MetaValue::Int(i) => ctor("DynInt", 2, vec![Value::Big { nat: false, digits: i.to_string() }]),
        MetaValue::Nat(n) => ctor("DynNat", 3, vec![meta_nat(*n)]),
        MetaValue::String(s) => ctor("DynString", 4, vec![string(s)]),
        MetaValue::Symbol(s) => ctor("DynSymbol", 5, vec![Value::Sym(s.clone())]),
        MetaValue::Bytes(b) => {
            ctor("DynBytes", 6, vec![Value::Bytes(std::rc::Rc::new(std::cell::RefCell::new(b.clone())))])
        }
        MetaValue::Option(inner) => {
            let items = inner.iter().map(|x| meta_dyn_constant(x, string_ctor)).collect();
            ctor("DynList", 7, vec![list(items)])
        }
        MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => {
            ctor("DynList", 7, vec![list(xs.iter().map(|x| meta_dyn_constant(x, string_ctor)).collect())])
        }
        MetaValue::Record { fields } => ctor(
            "DynRecord",
            8,
            vec![list(
                fields
                    .iter()
                    .map(|(k, x)| Value::Adt {
                        ctor: "Tuple.2".to_string(),
                        tag: 0,
                        fields: vec![string(k), meta_dyn_constant(x, string_ctor)],
                    })
                    .collect(),
            )],
        ),
        other => ctor("DynString", 4, vec![string(&other.to_canonical_json().to_string())]),
    }
}

impl Checker {
    /// The built-in row type of every table the registry declares before
    /// any program is read.
    fn install_meta_row_types(&mut self) {
        let registry = crate::meta_tables::TableRegistry::with_builtins();
        for schema in registry.all_schemas() {
            self.install_builtin_row_type(&schema.canonical_name, &schema.columns);
        }
    }

    /// Register the built-in record row type of the registry table
    /// `canonical`, unless a built-in of that name exists already (an
    /// `attr/*` table declared by two modules has one row type).
    fn install_builtin_row_type(&mut self, canonical: &str, columns: &[crate::meta_tables::ColumnSchema]) {
        let name = crate::meta_tables::row_type_name(canonical);
        let builtin_type = self.types.get(&name).is_some_and(|ts| ts.iter().any(|t| t.module == "<builtin>"));
        let builtin_value = self.values.get(&name).is_some_and(|vs| vs.iter().any(|v| v.module == "<builtin>"));
        if builtin_type || builtin_value {
            return;
        }
        let fields: Vec<(String, Ty)> = columns
            .iter()
            .map(|c| (c.name.clone(), meta_col_ty(&c.col_type)))
            .collect();
        let names: Vec<String> = fields.iter().map(|(n, _)| n.clone()).collect();
        self.register_family(&name, Vec::new(), vec![(name.clone(), 0, Vec::new(), fields, Vec::new())]);
        if let Some(kind) = self
            .types
            .get_mut(&name)
            .and_then(|ts| ts.iter_mut().find(|t| t.module == "<builtin>"))
        {
            kind.field_erased = vec![false; names.len()];
            kind.fields = Some(names);
        }
        self.meta_state.row_types.insert(name);
    }

    /// The row type of a user `meta attr` table (`attr/<name>`): the target
    /// columns, then the attribute's parameters or its payload.
    fn install_attr_row_type(
        &mut self,
        module: &str,
        name: &str,
        params: &[(String, crate::meta_tables::MetaColType)],
        payload: Option<crate::meta_tables::MetaColType>,
        span: ast::Span,
    ) {
        let mut scratch = crate::meta_tables::TableRegistry::empty();
        let id = scratch.register_attr_columns(module, name, params, payload, Vec::new(), span);
        if let Some(schema) = scratch.get(id) {
            let columns = schema.columns.clone();
            self.install_builtin_row_type(&schema.canonical_name.clone(), &columns);
        }
    }

    /// The row type of a `snapshot` leaf table (`snapshot/<name>`).
    fn install_snapshot_row_type(&mut self, name: &str) {
        use crate::meta_tables::{ColumnSchema, MetaColType};
        let column = |name: &str, index: u16| ColumnSchema {
            name: name.to_string(),
            col_type: MetaColType::String,
            index,
            indexed: index == 0,
        };
        self.install_builtin_row_type(&format!("snapshot/{name}"), &[column("key", 0), column("value", 1)]);
    }

    /// The record declaration a user `meta table T = { ... }` stands for:
    /// `data T = { ... }` with the table's fields, collected in the
    /// table's module like any other record. A table whose name is not a
    /// type name (a path, a builtin spelling), whose module declares the
    /// type itself, or whose column vocabulary the program does not have
    /// (no base library declares `String`) stays a schema only.
    fn meta_row_decl(
        &mut self,
        module: &str,
        flat: &[(Vec<ast::Attribute>, ast::Decl)],
        name: &ast::Name,
        fields: &[ast::FieldDecl],
        span: ast::Span,
    ) -> Option<ast::Decl> {
        let text = name.text.as_str();
        if !text.starts_with(|c: char| c.is_ascii_uppercase())
            || text.contains('/')
            || builtin_type_name(text)
            || reserved_data_type_name(text)
        {
            return None;
        }
        let declared_here = flat.iter().any(|(_, d)| match d {
            ast::Decl::Data(x) => x.name.text == text,
            ast::Decl::Codata(x) => x.name.text == text,
            ast::Decl::TypeAlias(x) => x.name.text == text,
            ast::Decl::OpaqueType(x) => x.name.text == text,
            ast::Decl::OpenData(x) => x.name.text == text,
            _ => false,
        });
        let vocabulary_present = fields.iter().all(|f| match f {
            ast::FieldDecl::Field(f) => self.meta_vocabulary_present(&f.ty),
            ast::FieldDecl::Splice(..) => false,
        });
        if declared_here || !vocabulary_present {
            return None;
        }
        self.meta_state.user_row_types.insert((module.to_string(), text.to_string()));
        self.meta_state.row_types.insert(nominal_identity(module, name));
        Some(ast::Decl::Data(ast::DataDecl {
            name: name.clone(),
            params: Vec::new(),
            kind: None,
            body: ast::DataBody::Record { ctor: None, fields: fields.to_vec() },
            deriving: Vec::new(),
            span,
        }))
    }

    /// Whether every vocabulary spelling a column type uses names a type the
    /// program declares (`String` needs `Data.String`, `ModulePath` needs
    /// `Data.Reflect`).
    #[crate::grows_stack]
    fn meta_vocabulary_present(&self, ty: &ast::Type) -> bool {
        match ty {
            ast::Type::Con(path, _) => {
                let parts = path.parts();
                let [name] = parts.as_slice() else { return true };
                let identity = meta_vocabulary_type(name)
                    .or_else(|| meta_vocabulary_container(name).map(|(identity, _)| identity));
                identity.map_or(true, |identity| self.known_type(identity).is_some())
            }
            ast::Type::App(head, arg, _) => {
                self.meta_vocabulary_present(head) && self.meta_vocabulary_present(arg)
            }
            ast::Type::Tuple(items, _) => items.iter().all(|t| self.meta_vocabulary_present(t)),
            _ => true,
        }
    }

    /// Resolve the column spellings of this module's `meta table` row
    /// records once every type head is known (Step 4). A spelling the
    /// module's scope resolves keeps its meaning; a relational vocabulary
    /// spelling it does not (`String` in a module that cannot see the
    /// prelude's, a `Set` column without `import data/set`) names the
    /// canonical type, as the column's descriptor always has.
    fn resolve_meta_row_columns(&self, module: &str, flat: &mut [(Vec<ast::Attribute>, ast::Decl)]) {
        for (_, decl) in flat.iter_mut() {
            let ast::Decl::Data(data) = decl else { continue };
            if !self
                .meta_state
                .user_row_types
                .contains(&(module.to_string(), data.name.text.clone()))
            {
                continue;
            }
            for field in data.fields_mut() {
                if let ast::FieldDecl::Field(field) = field {
                    field.ty = self.meta_column_type(&field.ty);
                }
            }
        }
    }

    #[crate::grows_stack]
    fn meta_column_type(&self, ty: &ast::Type) -> ast::Type {
        let resolves = |path: &ast::ConPath| self.lookup_type_path(path).is_ok();
        match ty {
            ast::Type::Con(path, span) => {
                let parts = path.parts();
                match parts.as_slice() {
                    [name] if !resolves(path) && self.lookup_type_alias_path(path).is_none() => {
                        match meta_vocabulary_type(name) {
                            Some(identity) if self.known_type(identity).is_some() => ast::Type::Elaborated(
                                Box::new(Scheme::mono(Ty::Adt(identity.to_string().into(), Vec::new()))),
                                *span,
                            ),
                            _ => ty.clone(),
                        }
                    }
                    _ => ty.clone(),
                }
            }
            ast::Type::App(..) => {
                let mut args = Vec::new();
                let mut head = ty;
                while let ast::Type::App(f, a, _) = head {
                    args.push(a.as_ref());
                    head = f.as_ref();
                }
                args.reverse();
                if let ast::Type::Con(path, span) = head {
                    let parts = path.parts();
                    if let [name] = parts.as_slice() {
                        if let Some((identity, arity)) = meta_vocabulary_container(name) {
                            if arity == args.len()
                                && !resolves(path)
                                && self.lookup_type_alias_path(path).is_none()
                                && self.known_type(identity).is_some()
                            {
                                let converted: Result<Vec<Ty>> = args
                                    .iter()
                                    .map(|a| self.conv_type(&self.meta_column_type(a), &[]))
                                    .collect();
                                if let Ok(converted) = converted {
                                    return ast::Type::Elaborated(
                                        Box::new(Scheme::mono(Ty::Adt(identity.to_string().into(), converted))),
                                        *span,
                                    );
                                }
                                return ty.clone();
                            }
                        }
                    }
                }
                let ast::Type::App(f, a, span) = ty else { unreachable!("matched above") };
                ast::Type::App(Box::new(self.meta_column_type(f)), Box::new(self.meta_column_type(a)), *span)
            }
            ast::Type::Tuple(items, span) => {
                ast::Type::Tuple(items.iter().map(|t| self.meta_column_type(t)).collect(), *span)
            }
            _ => ty.clone(),
        }
    }

    /// The checked constructor a `Value::Adt` or `MetaValue::Adt` names: a
    /// code generation unit (`data/core.Some`), or a bare constructor name
    /// of the expected type `identity`.
    fn meta_ctor(&self, ctor: &str, identity: Option<&str>) -> Option<(String, ValueInfo)> {
        if let Some((module, name)) = ctor.rsplit_once('.') {
            let info = self.qualified.get(&(module.to_string(), name.to_string()))?;
            return matches!(info.kind, ValueKind::Ctor { .. }).then(|| (ctor.to_string(), info.clone()));
        }
        let kind = self.known_type(identity?)?;
        let (name, _) = kind.ctors.iter().find(|(name, _)| name == ctor)?;
        let info = self.qualified.get(&(kind.module.clone(), name.clone()))?;
        Some((fn_id(&kind.module, name).0.to_string(), info.clone()))
    }

    /// The constructor without fields of the type `identity` that the
    /// compile-time word `w` is (its niche sentinel, or else its tag): its
    /// unit and tag.
    fn nullary_ctor_of_word(&self, identity: &str, w: i64) -> Option<(String, usize)> {
        let kind = self.known_type(identity)?;
        kind.ctors.iter().find_map(|(name, _)| {
            let info = self.qualified.get(&(kind.module.clone(), name.clone()))?;
            let ValueKind::Ctor { tag, runtime_arity: 0, .. } = &info.kind else {
                return None;
            };
            let unit = fn_id(&kind.module, name);
            let word = match self.niche_ctors.get(&unit) {
                Some((_, crate::check::NicheCtorPlan::Nullary { sentinel })) => *sentinel,
                _ => *tag as i64,
            };
            (word == w).then(|| (unit.0.to_string(), *tag))
        })
    }

    /// The field types of a constructor at the expected type's arguments.
    fn meta_ctor_field_tys(info: &ValueInfo, args: &[Ty]) -> Vec<Ty> {
        let ValueKind::Ctor { field_tys, field_erased, ty_params, .. } = &info.kind else {
            return Vec::new();
        };
        let map: HashMap<String, Ty> = ty_params.iter().cloned().zip(args.iter().cloned()).collect();
        field_tys
            .iter()
            .zip(field_erased)
            .filter(|(_, erased)| !**erased)
            .map(|(t, _)| Self::subst_ty(t, &map))
            .collect()
    }

    /// The type identity a constructor builds.
    fn meta_ctor_result(info: &ValueInfo) -> Option<String> {
        let mut current = &info.scheme.ty;
        loop {
            match current {
                Ty::Fun(_, _, _, rest) => current = rest,
                Ty::Pi { cod, .. } => current = cod,
                Ty::Adt(identity, _) => return Some(identity.to_string()),
                _ => return None,
            }
        }
    }

    /// The row type a record reaching a polymorphic position belongs to:
    /// the first row type, by identity, with exactly its field names, in
    /// any order (a record is read by field name, and the context functions
    /// build their rows in their own field order). Row types with the same
    /// fields have the same field types, so any of them carries the record.
    fn meta_row_type_of(&self, fields: &[(String, crate::meta_tables::MetaValue)]) -> Option<TypeKind> {
        self.meta_state.row_types.iter().find_map(|identity| {
            let kind = self.known_type(identity)?;
            let names = kind.fields.as_ref()?;
            (names.len() == fields.len() && names.iter().all(|n| fields.iter().any(|(f, _)| f == n)))
                .then(|| kind.clone())
        })
    }

    /// A record of the record type `kind`, its fields read from a row by
    /// name.
    fn meta_record_value(
        &self,
        kind: &TypeKind,
        args: &[Ty],
        fields: &[(String, crate::meta_tables::MetaValue)],
    ) -> std::result::Result<Value, String> {
        let names = kind.fields.as_ref().ok_or_else(|| format!("{} is not a record type", kind.name))?;
        let ctor = kind.ctors.first().map(|(n, _)| n.clone()).unwrap_or_else(|| kind.name.clone());
        let info = self
            .qualified
            .get(&(kind.module.clone(), ctor.clone()))
            .ok_or_else(|| format!("record type {} has no constructor", kind.name))?;
        let field_tys = Self::meta_ctor_field_tys(info, args);
        let mut out = Vec::with_capacity(field_tys.len());
        let runtime = names.iter().zip(&kind.field_erased).filter(|(_, erased)| !**erased);
        for ((name, _), field_ty) in runtime.zip(&field_tys) {
            let value = fields
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v)
                .ok_or_else(|| format!("a row passed as {} has no field `{name}`", kind.name))?;
            out.push(self.meta_to_value(value, Some(field_ty))?);
        }
        Ok(Value::Adt { ctor: fn_id(&kind.module, &ctor).0.to_string(), tag: 0, fields: out })
    }

    /// A `List` value of the relational elements.
    fn meta_list_value(
        &self,
        items: &[crate::meta_tables::MetaValue],
        elem: Option<&Ty>,
    ) -> std::result::Result<Value, String> {
        let mut list = Value::Adt { ctor: crate::known::LIST_NIL.to_string(), tag: 0, fields: Vec::new() };
        for item in items.iter().rev() {
            list = Value::Adt {
                ctor: crate::known::LIST_CONS.to_string(),
                tag: 1,
                fields: vec![self.meta_to_value(item, elem)?, list],
            };
        }
        Ok(list)
    }

    /// A balanced `Data.Set` tree over canonically sorted elements, with
    /// each node's cached height.
    #[crate::grows_stack]
    fn meta_set_value(
        &self,
        sorted: &[crate::meta_tables::MetaValue],
        elem: Option<&Ty>,
    ) -> std::result::Result<(Value, i64), String> {
        if sorted.is_empty() {
            return Ok((Value::Adt { ctor: crate::known::SET_TIP.to_string(), tag: 0, fields: Vec::new() }, 0));
        }
        let mid = sorted.len() / 2;
        let (left, lh) = self.meta_set_value(&sorted[..mid], elem)?;
        let (right, rh) = self.meta_set_value(&sorted[mid + 1..], elem)?;
        let height = 1 + lh.max(rh);
        let node = Value::Adt {
            ctor: crate::known::SET_BIN.to_string(),
            tag: 1,
            fields: vec![Value::Word(height), self.meta_to_value(&sorted[mid], elem)?, left, right],
        };
        Ok((node, height))
    }

    /// A balanced `Data.Map` search tree over key-sorted entries.
    #[crate::grows_stack]
    fn meta_map_value(
        &self,
        sorted: &[(crate::meta_tables::MetaValue, crate::meta_tables::MetaValue)],
        key: Option<&Ty>,
        value: Option<&Ty>,
    ) -> std::result::Result<Value, String> {
        if sorted.is_empty() {
            return Ok(Value::Adt { ctor: crate::known::MAP_TIP.to_string(), tag: 0, fields: Vec::new() });
        }
        let mid = sorted.len() / 2;
        let (k, v) = &sorted[mid];
        Ok(Value::Adt {
            ctor: crate::known::MAP_BIN.to_string(),
            tag: 1,
            fields: vec![
                self.meta_to_value(k, key)?,
                self.meta_to_value(v, value)?,
                self.meta_map_value(&sorted[..mid], key, value)?,
                self.meta_map_value(&sorted[mid + 1..], key, value)?,
            ],
        })
    }

    /// The compile-time value of a relational value at the Cinch type `ty`
    /// (`None`, a type parameter or an unsolved type when the receiving
    /// position is polymorphic, where the value's own shape decides).
    #[crate::grows_stack]
    fn meta_to_value(
        &self,
        v: &crate::meta_tables::MetaValue,
        ty: Option<&Ty>,
    ) -> std::result::Result<Value, String> {
        use crate::known;
        use crate::meta_tables::{MetaData, MetaValue};
        let ty = ty.filter(|t| !matches!(t, Ty::Param(_) | Ty::Meta(_)));
        let (identity, args): (Option<&str>, &[Ty]) = match ty {
            Some(Ty::Adt(identity, args)) => (Some(identity.as_str()), args.as_slice()),
            _ => (None, &[]),
        };
        let arg = |i: usize| args.get(i);
        // Whether the receiving type reads text: a string, a symbol, a name
        // or a text handle takes any string-like relational value.
        let textual = matches!(ty, Some(Ty::Sym))
            || matches!(identity, Some(id) if id == known::STRING || id == "Name" || TEXT_HANDLES.contains(&id));
        let text = |s: &str| match (ty, identity) {
            (Some(Ty::Sym), _) => Value::Sym(s.to_string()),
            (_, Some("Name")) => Value::Name(s.to_string()),
            (_, Some(id)) if TEXT_HANDLES.contains(&id) => meta_handle(id, vec![Value::Str(s.to_string())]),
            _ => Value::Str(s.to_string()),
        };
        let number = |digits: String, nat: bool, word: i64| match ty {
            Some(Ty::Prim(_)) => Value::Word(word),
            Some(Ty::Nat) => Value::Big { nat: true, digits },
            Some(Ty::Int) => Value::Big { nat: false, digits },
            _ => Value::Big { nat, digits },
        };
        if identity == Some(known::META_DYN) {
            return Ok(self.meta_dyn_value(v));
        }
        Ok(match v {
            MetaValue::Unit => Value::Unit,
            MetaValue::Bool(b) => Value::Bool(*b),
            MetaValue::Int(i) => number(i.to_string(), false, *i as i64),
            MetaValue::Nat(n) => number(n.to_string(), true, *n as i64),
            MetaValue::Char(c) => Value::Word(*c as i64),
            MetaValue::String(s) => text(s),
            MetaValue::Bytes(b) => Value::Bytes(std::rc::Rc::new(std::cell::RefCell::new(b.clone()))),
            MetaValue::Symbol(s) if !textual => Value::Sym(s.clone()),
            MetaValue::Symbol(s) => text(s),
            MetaValue::ModulePath(s) | MetaValue::TypeId(s) | MetaValue::TypeExpr(s) | MetaValue::Scheme(s) => {
                let own = match v {
                    MetaValue::ModulePath(_) => known::MODULE_PATH,
                    MetaValue::TypeId(_) => known::TYPE_ID,
                    MetaValue::TypeExpr(_) => known::TYPE_EXPR,
                    _ => known::SCHEME,
                };
                if textual {
                    text(s)
                } else {
                    meta_handle(own, vec![Value::Str(s.clone())])
                }
            }
            // A lemma side crosses only as its own handle: no text value
            // stands for one.
            MetaValue::ExprPattern(s) => meta_handle(known::EXPR_PATTERN, vec![Value::Str(s.clone())]),
            MetaValue::ExprTemplate(s) => meta_handle(known::EXPR_TEMPLATE, vec![Value::Str(s.clone())]),
            MetaValue::Span(line, col) => match ty {
                Some(Ty::Tuple(_)) => Value::Adt {
                    ctor: "Tuple.2".to_string(),
                    tag: 0,
                    fields: vec![meta_nat(u128::from(*line)), meta_nat(u128::from(*col))],
                },
                _ => meta_handle(known::SPAN, vec![meta_nat(u128::from(*line)), meta_nat(u128::from(*col))]),
            },
            MetaValue::ExpId(n) | MetaValue::CoreExprId(n) | MetaValue::CoreVarId(n) | MetaValue::CoreBlockId(n) => {
                let own = match v {
                    MetaValue::ExpId(_) => known::EXP_ID,
                    MetaValue::CoreExprId(_) => known::CORE_EXPR_ID,
                    MetaValue::CoreVarId(_) => known::CORE_VAR_ID,
                    _ => known::CORE_BLOCK_ID,
                };
                match ty {
                    Some(Ty::Nat | Ty::Int | Ty::Prim(_)) => number(n.to_string(), true, i64::from(*n)),
                    _ => meta_handle(own, vec![meta_nat(u128::from(*n))]),
                }
            }
            MetaValue::DeclAst(s) | MetaValue::ExprAst(s) => match identity {
                None | Some(known::STRING) => Value::Str(s.clone()),
                Some(other) => {
                    return Err(format!("a rendered syntax value cannot cross into a `meta fn` as {other}"));
                }
            },
            MetaValue::Option(None) => {
                Value::Adt { ctor: known::OPTION_NONE.to_string(), tag: 0, fields: Vec::new() }
            }
            MetaValue::Option(Some(inner)) => Value::Adt {
                ctor: known::OPTION_SOME.to_string(),
                tag: 1,
                fields: vec![self.meta_to_value(inner, arg(0).filter(|_| identity == Some(known::OPTION)))?],
            },
            MetaValue::List(items) | MetaValue::Set(items) => {
                let as_set = match identity {
                    Some(known::SET) => true,
                    Some(known::LIST) => false,
                    _ => matches!(v, MetaValue::Set(_)),
                };
                let elem = arg(0).filter(|_| matches!(identity, Some(known::SET | known::LIST)));
                if as_set {
                    let mut sorted = items.clone();
                    sorted.sort_by(MetaValue::meta_compare);
                    sorted.dedup_by(|a, b| a.meta_eq(b));
                    self.meta_set_value(&sorted, elem)?.0
                } else {
                    self.meta_list_value(items, elem)?
                }
            }
            MetaValue::Map(entries) => {
                let typed = identity == Some(known::MAP);
                let mut sorted = entries.clone();
                sorted.sort_by(|(a, _), (b, _)| a.meta_compare(b));
                self.meta_map_value(&sorted, arg(0).filter(|_| typed), arg(1).filter(|_| typed))?
            }
            MetaValue::Tuple(items) => match items.as_slice() {
                [] => Value::Unit,
                [only] => self.meta_to_value(only, ty)?,
                _ => {
                    let elems: Vec<Option<&Ty>> = match ty {
                        Some(Ty::Tuple(ts)) if ts.len() == items.len() => ts.iter().map(Some).collect(),
                        _ => vec![None; items.len()],
                    };
                    Value::Adt {
                        ctor: format!("Tuple.{}", items.len()),
                        tag: 0,
                        fields: items
                            .iter()
                            .zip(elems)
                            .map(|(x, t)| self.meta_to_value(x, t))
                            .collect::<std::result::Result<_, _>>()?,
                    }
                }
            },
            MetaValue::Adt { ctor, tag, fields } => {
                if ctor == "__meta_ast_decls" {
                    if let Some(ds) = self.meta_state.ast_payloads.get_decls(v) {
                        return Ok(Value::Decls(ds.to_vec()));
                    }
                }
                if ctor == "__meta_ast_expr" {
                    if let Some(t) = self.meta_state.ast_payloads.get_expr(v) {
                        return Ok(Value::Code(t.clone()));
                    }
                }
                let resolved = self.meta_ctor(ctor, identity);
                let field_tys = resolved
                    .as_ref()
                    .map(|(_, info)| Self::meta_ctor_field_tys(info, args))
                    .unwrap_or_default();
                Value::Adt {
                    ctor: resolved.map(|(unit, _)| unit).unwrap_or_else(|| ctor.clone()),
                    tag: *tag as usize,
                    fields: fields
                        .iter()
                        .enumerate()
                        .map(|(i, f)| self.meta_to_value(f, field_tys.get(i)))
                        .collect::<std::result::Result<_, _>>()?,
                }
            }
            MetaValue::Record { fields } => {
                let kind = match identity {
                    Some(identity) => self.known_type(identity).filter(|k| k.fields.is_some()).cloned(),
                    None => self.meta_row_type_of(fields),
                };
                let kind = kind.ok_or_else(|| match ty {
                    Some(t) => format!("a row cannot cross into a `meta fn` as {t}; it needs its row type"),
                    None => "a row reached a polymorphic `meta fn` parameter, and no row type has its fields; give the parameter its row type".to_string(),
                })?;
                self.meta_record_value(&kind, args, fields)?
            }
            MetaValue::Bottom | MetaValue::Conflict(..) => {
                return Err("a lattice's bottom or conflict cell cannot cross into a `meta fn`".to_string());
            }
        })
    }

    /// The relational value of a compile-time result at the Cinch type it
    /// was produced at (`None` when the result type is polymorphic, where the
    /// value's constructor decides).
    #[crate::grows_stack]
    fn value_to_meta(&mut self, v: &Value, ty: Option<&Ty>) -> crate::meta_tables::MetaValue {
        use crate::meta_tables::MetaValue;
        let ty = ty.filter(|t| !matches!(t, Ty::Param(_) | Ty::Meta(_)));
        match v {
            Value::Unit => MetaValue::Unit,
            Value::Bool(b) => MetaValue::Bool(*b),
            // A constructor without fields is a word at compile time; it
            // crosses as the constructor of the type it was produced at.
            Value::Word(w) => {
                let ctor = match ty {
                    Some(Ty::Adt(identity, _)) => self.nullary_ctor_of_word(identity, *w),
                    _ => None,
                };
                match (ctor, ty) {
                    (Some((ctor, tag)), _) => MetaValue::Adt { ctor, tag: tag as u32, fields: Vec::new() },
                    (None, Some(Ty::Prim(Scalar::Char))) => {
                        char::from_u32(*w as u32).map(MetaValue::Char).unwrap_or(MetaValue::Int(i128::from(*w)))
                    }
                    (None, Some(Ty::Nat | Ty::Prim(Scalar::U8 | Scalar::U16 | Scalar::U32 | Scalar::U64 | Scalar::Usize)))
                        if *w >= 0 =>
                    {
                        MetaValue::Nat(*w as u128)
                    }
                    _ => MetaValue::Int(i128::from(*w)),
                }
            }
            Value::Big { nat, digits } => {
                let parsed = if *nat {
                    digits.parse::<u128>().ok().map(MetaValue::Nat)
                } else {
                    digits.parse::<i128>().ok().map(MetaValue::Int)
                };
                parsed.unwrap_or_else(|| MetaValue::String(digits.clone()))
            }
            Value::Str(s) => MetaValue::String(s.clone()),
            Value::Sym(s) | Value::Name(s) => MetaValue::Symbol(s.clone()),
            Value::Bytes(b) => MetaValue::Bytes(b.borrow().clone()),
            Value::Decls(ds) => self.meta_state.ast_payloads.push_decls(ds.clone()),
            Value::Code(t) => self.meta_state.ast_payloads.push_expr(t.clone()),
            Value::Adt { ctor, tag, fields } => self.adt_to_meta(ctor, *tag, fields, ty),
            other => MetaValue::String(value_kind_name(other).to_string()),
        }
    }

    #[crate::grows_stack]
    fn adt_to_meta(&mut self, ctor: &str, tag: usize, fields: &[Value], ty: Option<&Ty>) -> crate::meta_tables::MetaValue {
        use crate::known;
        use crate::meta_tables::MetaValue;
        if ctor.starts_with("Tuple.") {
            let elems: Vec<Option<Ty>> = match ty {
                Some(Ty::Tuple(ts)) if ts.len() == fields.len() => ts.iter().cloned().map(Some).collect(),
                _ => vec![None; fields.len()],
            };
            return MetaValue::Tuple(
                fields.iter().zip(elems).map(|(f, t)| self.value_to_meta(f, t.as_ref())).collect(),
            );
        }
        let resolved = self.meta_ctor(ctor, None);
        let (identity, args): (Option<String>, Vec<Ty>) = match ty {
            Some(Ty::Adt(identity, args)) => (Some(identity.to_string()), args.clone()),
            _ => (resolved.as_ref().and_then(|(_, info)| Self::meta_ctor_result(info)), Vec::new()),
        };
        let arg = |i: usize| args.get(i).cloned();
        // A compile-time string is either the interpreter's text or the
        // `StrBuf` block over its UTF-8 bytes that string code builds.
        let string_of = |v: Option<&Value>| match v {
            Some(Value::Str(s)) => s.clone(),
            Some(Value::Bytes(bytes)) => String::from_utf8_lossy(&bytes.borrow()).into_owned(),
            Some(Value::Adt { fields, .. }) => match fields.first() {
                Some(Value::Bytes(bytes)) => String::from_utf8_lossy(&bytes.borrow()).into_owned(),
                _ => String::new(),
            },
            _ => String::new(),
        };
        let text = |f: &[Value]| string_of(f.first());
        let small = |f: Option<&Value>| match f {
            Some(Value::Big { digits, .. }) => digits.parse::<u32>().unwrap_or(0),
            Some(Value::Word(w)) => *w as u32,
            _ => 0,
        };
        match identity.as_deref() {
            Some(known::LIST) => {
                let elem = arg(0);
                let mut out = Vec::new();
                let mut current = (tag, fields);
                while let (1, [head, tail]) = (current.0, current.1) {
                    out.push(self.value_to_meta(head, elem.as_ref()));
                    match tail {
                        Value::Adt { tag, fields, .. } => current = (*tag, fields.as_slice()),
                        _ => break,
                    }
                }
                MetaValue::List(out)
            }
            Some(known::OPTION) => match fields.first() {
                Some(inner) if tag == 1 => MetaValue::Option(Some(Box::new(self.value_to_meta(inner, arg(0).as_ref())))),
                _ => MetaValue::Option(None),
            },
            Some(known::SET) => {
                let mut out = Vec::new();
                self.set_tree_to_meta(tag, fields, arg(0).as_ref(), &mut out);
                MetaValue::set(out)
            }
            Some(known::MAP) => {
                let mut out = Vec::new();
                self.map_tree_to_meta(tag, fields, arg(0).as_ref(), arg(1).as_ref(), &mut out);
                MetaValue::map(out)
            }
            // `StrBuf`'s one field is the UTF-8 buffer.
            Some(known::STRING) => MetaValue::String(text(fields)),
            Some(known::MODULE_PATH) => MetaValue::ModulePath(text(fields)),
            Some(known::TYPE_ID) => MetaValue::TypeId(text(fields)),
            Some(known::TYPE_EXPR) => MetaValue::TypeExpr(text(fields)),
            Some(known::SCHEME) => MetaValue::Scheme(text(fields)),
            Some(known::EXPR_PATTERN) => MetaValue::ExprPattern(text(fields)),
            Some(known::EXPR_TEMPLATE) => MetaValue::ExprTemplate(text(fields)),
            Some(known::SPAN) => MetaValue::Span(small(fields.first()), small(fields.get(1))),
            Some(known::EXP_ID) => MetaValue::ExpId(small(fields.first())),
            Some(known::CORE_EXPR_ID) => MetaValue::CoreExprId(small(fields.first())),
            Some(known::CORE_VAR_ID) => MetaValue::CoreVarId(small(fields.first())),
            Some(known::CORE_BLOCK_ID) => MetaValue::CoreBlockId(small(fields.first())),
            Some(known::META_DYN) => self.meta_dyn_to_meta(ctor, fields),
            Some(identity) => {
                let kind = self.known_type(identity).cloned();
                let info = resolved.map(|(_, info)| info);
                let field_tys = info.as_ref().map(|info| Self::meta_ctor_field_tys(info, &args)).unwrap_or_default();
                let converted: Vec<MetaValue> = fields
                    .iter()
                    .enumerate()
                    .map(|(i, f)| self.value_to_meta(f, field_tys.get(i)))
                    .collect();
                match kind.as_ref().and_then(|k| k.fields.as_ref().map(|names| (names, &k.field_erased))) {
                    Some((names, erased)) => MetaValue::Record {
                        fields: names
                            .iter()
                            .zip(erased)
                            .filter(|(_, e)| !**e)
                            .map(|(n, _)| n.clone())
                            .zip(converted)
                            .collect(),
                    },
                    None => MetaValue::Adt { ctor: ctor.to_string(), tag: tag as u32, fields: converted },
                }
            }
            None => MetaValue::Adt {
                ctor: ctor.to_string(),
                tag: tag as u32,
                fields: fields.iter().map(|f| self.value_to_meta(f, None)).collect(),
            },
        }
    }

    /// A relational value as the `MetaDyn` it is in Cinch: the constructor
    /// of its kind. A handle or a lattice cell has no constructor of its
    /// own and is held as its canonical text.
    #[crate::grows_stack]
    fn meta_dyn_value(&self, v: &crate::meta_tables::MetaValue) -> Value {
        use crate::meta_tables::{MetaData, MetaValue};
        let ctor = |name: &str, tag: usize, fields: Vec<Value>| Value::Adt {
            ctor: format!("data/reflect.{name}"),
            tag,
            fields,
        };
        let list = |items: Vec<Value>| {
            items.into_iter().rev().fold(
                Value::Adt { ctor: crate::known::LIST_NIL.to_string(), tag: 0, fields: Vec::new() },
                |tail, head| Value::Adt { ctor: crate::known::LIST_CONS.to_string(), tag: 1, fields: vec![head, tail] },
            )
        };
        match v {
            MetaValue::Unit => ctor("DynUnit", 0, Vec::new()),
            MetaValue::Bool(b) => ctor("DynBool", 1, vec![Value::Bool(*b)]),
            MetaValue::Int(i) => ctor("DynInt", 2, vec![Value::Big { nat: false, digits: i.to_string() }]),
            MetaValue::Nat(n) => ctor("DynNat", 3, vec![meta_nat(*n)]),
            MetaValue::String(s) => ctor("DynString", 4, vec![Value::Str(s.clone())]),
            MetaValue::Symbol(s) => ctor("DynSymbol", 5, vec![Value::Sym(s.clone())]),
            MetaValue::Bytes(b) => {
                ctor("DynBytes", 6, vec![Value::Bytes(std::rc::Rc::new(std::cell::RefCell::new(b.clone())))])
            }
            MetaValue::Option(inner) => match inner {
                None => ctor("DynList", 7, vec![list(Vec::new())]),
                Some(x) => ctor("DynList", 7, vec![list(vec![self.meta_dyn_value(x)])]),
            },
            MetaValue::List(xs) | MetaValue::Set(xs) | MetaValue::Tuple(xs) => {
                ctor("DynList", 7, vec![list(xs.iter().map(|x| self.meta_dyn_value(x)).collect())])
            }
            MetaValue::Record { fields } => ctor(
                "DynRecord",
                8,
                vec![list(
                    fields
                        .iter()
                        .map(|(k, x)| Value::Adt {
                            ctor: "Tuple.2".to_string(),
                            tag: 0,
                            fields: vec![Value::Str(k.clone()), self.meta_dyn_value(x)],
                        })
                        .collect(),
                )],
            ),
            other => ctor("DynString", 4, vec![Value::Str(other.to_canonical_json().to_string())]),
        }
    }

    /// The relational value a `MetaDyn` stands for: the value its
    /// constructor holds, so a `MetaDyn` column stores the plain value
    /// (`DynSymbol 'x` is the symbol `x`).
    #[crate::grows_stack]
    fn meta_dyn_to_meta(&mut self, ctor: &str, fields: &[Value]) -> crate::meta_tables::MetaValue {
        use crate::meta_tables::MetaValue;
        let string = Ty::Adt(crate::known::STRING.to_string().into(), Vec::new());
        let first = fields.first().cloned().unwrap_or(Value::Unit);
        // The elements of a Cinch list value.
        fn elems(mut v: &Value) -> Vec<&Value> {
            let mut out = Vec::new();
            while let Value::Adt { tag: 1, fields, .. } = v {
                let [head, tail] = fields.as_slice() else { break };
                out.push(head);
                v = tail;
            }
            out
        }
        match ctor.rsplit('.').next().unwrap_or(ctor) {
            "DynUnit" => MetaValue::Unit,
            "DynBool" => self.value_to_meta(&first, Some(&Ty::Bool)),
            "DynInt" => self.value_to_meta(&first, Some(&Ty::Int)),
            "DynNat" => self.value_to_meta(&first, Some(&Ty::Nat)),
            "DynString" => self.value_to_meta(&first, Some(&string)),
            "DynSymbol" => self.value_to_meta(&first, Some(&Ty::Sym)),
            "DynBytes" => self.value_to_meta(&first, Some(&Ty::Bytes)),
            "DynList" => MetaValue::List(
                elems(&first)
                    .into_iter()
                    .map(|x| match x {
                        Value::Adt { ctor, fields, .. } => self.meta_dyn_to_meta(ctor, fields),
                        _ => MetaValue::Unit,
                    })
                    .collect(),
            ),
            "DynRecord" => {
                let mut out = Vec::new();
                for pair in elems(&first) {
                    let Value::Adt { fields: kv, .. } = pair else { continue };
                    let [k, Value::Adt { ctor, fields, .. }] = kv.as_slice() else { continue };
                    if let MetaValue::String(name) = self.value_to_meta(k, Some(&string)) {
                        let value = self.meta_dyn_to_meta(ctor, fields);
                        out.push((name, value));
                    }
                }
                MetaValue::Record { fields: out }
            }
            _ => MetaValue::Unit,
        }
    }

    /// The elements of a `Data.Set` tree, in order.
    #[crate::grows_stack]
    fn set_tree_to_meta(&mut self, tag: usize, fields: &[Value], elem: Option<&Ty>, out: &mut Vec<crate::meta_tables::MetaValue>) {
        let (1, [_, x, left, right]) = (tag, fields) else { return };
        if let Value::Adt { tag, fields, .. } = left {
            self.set_tree_to_meta(*tag, fields, elem, out);
        }
        out.push(self.value_to_meta(x, elem));
        if let Value::Adt { tag, fields, .. } = right {
            self.set_tree_to_meta(*tag, fields, elem, out);
        }
    }

    /// The entries of a `Data.Map` tree, in order.
    #[crate::grows_stack]
    fn map_tree_to_meta(
        &mut self,
        tag: usize,
        fields: &[Value],
        key: Option<&Ty>,
        value: Option<&Ty>,
        out: &mut Vec<(crate::meta_tables::MetaValue, crate::meta_tables::MetaValue)>,
    ) {
        let (1, [k, v, left, right]) = (tag, fields) else { return };
        if let Value::Adt { tag, fields, .. } = left {
            self.map_tree_to_meta(*tag, fields, key, value, out);
        }
        let entry = (self.value_to_meta(k, key), self.value_to_meta(v, value));
        out.push(entry);
        if let Value::Adt { tag, fields, .. } = right {
            self.map_tree_to_meta(*tag, fields, key, value, out);
        }
    }
}
