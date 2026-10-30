//! A declarative builder for GraphQL queries, ported from xhire's (`@xhire/common`,
//! packages/common/src/graphql/builder.ts): a query is built one step at a time, each step taking
//! the builder and handing it back with one more part, and printed once, so no query is ever
//! written as text by hand, nor a value pasted into one.
//!
//! ```
//! use xsocial_core::graphql::{Query, Selects, variable};
//!
//! let profile = Query::named("Profile")
//!     .variable("login", "String!")
//!     .field("user", |user| user.args([("login", variable("login"))]).select(["login", "name"]));
//!
//! assert_eq!(
//!     profile.print().unwrap(),
//!     "query Profile($login: String!) {\n\tuser(login: $login) {\n\t\tlogin\n\t\tname\n\t}\n}"
//! );
//! ```
//!
//! [`Selects::field`] selects a field with what it selects in turn, [`Field::alias`] aliases it,
//! [`Field::args`] gives it its arguments, [`Selects::on`] selects only for one type of a union
//! (`... on PullRequest { … }`), [`Selects::include`] adds a [`Fragment`] built once for a part
//! used in several places, and [`Selects::fields`] selects one field once per item, each under
//! its own alias. A value is a [`variable`], an [`enumeration`] value, or Rust's own text,
//! numbers and booleans, printed as GraphQL literals (text escaped as JSON escapes it).
//!
//! xhire's builder is typed by a declared schema, so TypeScript checks every field's name; Rust
//! has no such types here, so what it can't see is checked as [`Query::print`] prints: a name
//! GraphQL doesn't take, two fields answering under one key, a variable declared twice, used but
//! not declared or declared but not used, or a query selecting nothing. The answers are read by
//! serde structs naming the same fields (api/src/issues/github.rs).

/// One level of the printed query.
const INDENT: &str = "\t";

/// A value an argument takes.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    /// One of the query's variables: `$login`.
    Variable(String),
    /// An enum value, printed bare: `ISSUE`, never `"ISSUE"`.
    Enum(String),
    Text(String),
    Int(i64),
    Bool(bool),
    List(Vec<Input>),
    /// An input object, its fields in order: `{field: PUSHED_AT, direction: DESC}`.
    Object(Vec<(String, Input)>),
}

/// One of the query's variables, as an argument's value: `variable("login")` prints `$login`.
pub fn variable(name: &str) -> Input {
    Input::Variable(name.to_string())
}

/// An enum value, as an argument's value: `enumeration("ISSUE")` prints `ISSUE`.
pub fn enumeration(value: &str) -> Input {
    Input::Enum(value.to_string())
}

impl From<&str> for Input {
    fn from(text: &str) -> Self {
        Input::Text(text.to_string())
    }
}

impl From<String> for Input {
    fn from(text: String) -> Self {
        Input::Text(text)
    }
}

impl From<i64> for Input {
    fn from(number: i64) -> Self {
        Input::Int(number)
    }
}

/// A number written in place, `20`, which Rust reads as an `i32`.
impl From<i32> for Input {
    fn from(number: i32) -> Self {
        Input::Int(i64::from(number))
    }
}

impl From<u32> for Input {
    fn from(number: u32) -> Self {
        Input::Int(i64::from(number))
    }
}

impl From<bool> for Input {
    fn from(value: bool) -> Self {
        Input::Bool(value)
    }
}

/// One selection: a field, or the fields read only for one type (`... on PullRequest { … }`).
#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    Field(Field),
    On {
        type_name: String,
        selections: Vec<Selection>,
    },
}

/// A field being built: `alias: name(args) { selections }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    name: String,
    alias: Option<String>,
    args: Vec<(String, Input)>,
    selections: Vec<Selection>,
}

/// A part selected in several places, built once on its type and [`Selects::include`]d.
#[derive(Debug, Clone, PartialEq)]
pub struct Fragment {
    type_name: String,
    selections: Vec<Selection>,
}

/// A query being built: its name, its variables with their types, and what it selects.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    name: String,
    variables: Vec<(String, String)>,
    selections: Vec<Selection>,
}

/// What a query, a field and a fragment all select in, the same way.
pub trait Selects: Sized {
    /// What it selects so far, to add to.
    fn selections(&mut self) -> &mut Vec<Selection>;

    /// Selects fields taking no arguments and selecting nothing within:
    /// `select(["login", "name"])`.
    fn select<'a>(mut self, names: impl IntoIterator<Item = &'a str>) -> Self {
        let fields = names
            .into_iter()
            .map(|name| Selection::Field(Field::new(name)));
        self.selections().extend(fields);
        self
    }

    /// Selects the field `name`, as `build` builds it: its alias, arguments and selections.
    /// `field("user", |user| user.args([("login", "sara".into())]).select(["login"]))`.
    fn field(mut self, name: &str, build: impl FnOnce(Field) -> Field) -> Self {
        let field = build(Field::new(name));
        self.selections().push(Selection::Field(field));
        self
    }

    /// Selects the field `name` once per item, under the item's alias, each built by `build`
    /// from its item: for what is known only as the query is built.
    /// `fields("repository", [("p0", 118), ("p1", 7)], |repository, number| …)` →
    /// `p0: repository(…) { … }  p1: repository(…) { … }`.
    fn fields<I>(
        mut self,
        name: &str,
        items: impl IntoIterator<Item = (String, I)>,
        build: impl Fn(Field, I) -> Field,
    ) -> Self {
        let fields = items
            .into_iter()
            .map(|(alias, item)| Selection::Field(build(Field::new(name).alias(&alias), item)));
        self.selections().extend(fields);
        self
    }

    /// Selects fields only when the value is of `type_name`, one of a union's:
    /// `on("PullRequest", |pull| pull.select(["number"]))` → `... on PullRequest { number }`.
    fn on(mut self, type_name: &str, build: impl FnOnce(Fragment) -> Fragment) -> Self {
        let fragment = build(Fragment::on(type_name));
        self.selections().push(Selection::On {
            type_name: fragment.type_name,
            selections: fragment.selections,
        });
        self
    }

    /// Adds the fields of a fragment built once, on the same type.
    fn include(mut self, fragment: &Fragment) -> Self {
        self.selections()
            .extend(fragment.selections.iter().cloned());
        self
    }
}

impl Field {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            alias: None,
            args: Vec::new(),
            selections: Vec::new(),
        }
    }

    /// Answers under `alias`: `alias("p0")` prints `p0: repository(…)`.
    pub fn alias(mut self, alias: &str) -> Self {
        self.alias = Some(alias.to_string());
        self
    }

    /// Gives the field its arguments, in order: `args([("first", 20.into())])`.
    pub fn args<'a>(mut self, args: impl IntoIterator<Item = (&'a str, Input)>) -> Self {
        let args = args
            .into_iter()
            .map(|(name, value)| (name.to_string(), value));
        self.args.extend(args);
        self
    }

    /// The key it answers under: its alias, or its name.
    fn key(&self) -> &str {
        self.alias.as_deref().unwrap_or(&self.name)
    }
}

impl Selects for Field {
    fn selections(&mut self) -> &mut Vec<Selection> {
        &mut self.selections
    }
}

impl Fragment {
    /// A fragment on `type_name`, selecting nothing yet: `Fragment::on("PullRequest")`.
    pub fn on(type_name: &str) -> Self {
        Self {
            type_name: type_name.to_string(),
            selections: Vec::new(),
        }
    }
}

impl Selects for Fragment {
    fn selections(&mut self) -> &mut Vec<Selection> {
        &mut self.selections
    }
}

impl Query {
    /// A query named `name`, selecting nothing yet: `Query::named("Profile")`.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_string(),
            variables: Vec::new(),
            selections: Vec::new(),
        }
    }

    /// Declares a variable of a type: `variable("login", "String!")`.
    pub fn variable(mut self, name: &str, type_name: &str) -> Self {
        self.variables
            .push((name.to_string(), type_name.to_string()));
        self
    }

    /// The query as GraphQL text, once checked (see the module's overview); why it can't be
    /// printed otherwise: "the variable after is declared but not used".
    pub fn print(&self) -> Result<String, String> {
        self.check()?;
        let head = if self.variables.is_empty() {
            self.name.clone()
        } else {
            let declared: Vec<String> = self
                .variables
                .iter()
                .map(|(name, type_name)| format!("${name}: {type_name}"))
                .collect();
            format!("{}({})", self.name, declared.join(", "))
        };
        Ok(format!("query {head} {}", block(&self.selections, 0)))
    }

    /// Why the query can't be printed, if it can't.
    fn check(&self) -> Result<(), String> {
        named(&self.name, "operation")?;
        if self.selections.is_empty() {
            return Err(format!("the query {} selects nothing", self.name));
        }

        // Its variables: each a GraphQL name of a type GraphQL reads, declared once.
        for (index, (name, type_name)) in self.variables.iter().enumerate() {
            named(name, "variable")?;
            if !is_type(type_name) {
                return Err(format!("GraphQL takes no variable type {type_name}"));
            }
            if self.variables[..index]
                .iter()
                .any(|(other, _)| other == name)
            {
                return Err(format!("the variable {name} is declared twice"));
            }
        }

        // What it selects, then the variables it uses: each declared, and each declared used.
        checked(&self.selections)?;
        let used = used_variables(&self.selections);
        if let Some(name) = used
            .iter()
            .find(|name| !self.variables.iter().any(|(declared, _)| declared == *name))
        {
            return Err(format!("the variable {name} is used but not declared"));
        }
        if let Some((name, _)) = self.variables.iter().find(|(name, _)| !used.contains(name)) {
            return Err(format!("the variable {name} is declared but not used"));
        }
        Ok(())
    }
}

impl Selects for Query {
    fn selections(&mut self) -> &mut Vec<Selection> {
        &mut self.selections
    }
}

/// `name` when GraphQL takes it as a name (`[_A-Za-z][_0-9A-Za-z]*`); else why not, `what`
/// naming it: "GraphQL takes no field named \"pull request\"".
fn named<'a>(name: &'a str, what: &str) -> Result<&'a str, String> {
    let mut characters = name.chars();
    let first = characters
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic());
    let rest = characters.all(|character| character == '_' || character.is_ascii_alphanumeric());
    if first && rest {
        Ok(name)
    } else {
        Err(format!("GraphQL takes no {what} named {name:?}"))
    }
}

/// Whether GraphQL reads `type_name` as a variable's type: a named type or a list of one, either
/// non-null. `String!`, `[ID!]!`, `Int` are; `[[ID]]`, `String!!`, `` are not.
fn is_type(type_name: &str) -> bool {
    let outer = type_name.strip_suffix('!').unwrap_or(type_name);
    let inner = match outer
        .strip_prefix('[')
        .and_then(|list| list.strip_suffix(']'))
    {
        Some(item) => item.strip_suffix('!').unwrap_or(item),
        None => outer,
    };
    named(inner, "type").is_ok()
}

/// Why `selections` can't be printed, if they can't: a name GraphQL doesn't take, or two fields
/// answering under one key at the same level ("give one an alias"), at any depth.
fn checked(selections: &[Selection]) -> Result<(), String> {
    let mut keys: Vec<&str> = Vec::new();
    for selection in selections {
        match selection {
            Selection::Field(field) => {
                named(&field.name, "field")?;
                if let Some(alias) = &field.alias {
                    named(alias, "alias")?;
                }
                for (name, value) in &field.args {
                    named(name, "argument")?;
                    checked_input(value)?;
                }
                if keys.contains(&field.key()) {
                    return Err(format!(
                        "two fields answer under {}; give one an alias",
                        field.key()
                    ));
                }
                keys.push(field.key());
                checked(&field.selections)?;
            }
            Selection::On {
                type_name,
                selections,
            } => {
                named(type_name, "type")?;
                checked(selections)?;
            }
        }
    }
    Ok(())
}

/// Why `value` can't be printed, if it can't: a variable, an input field or an enum value
/// GraphQL takes no such name for (`true`, `false` and `null` are its literals, never enum values).
fn checked_input(value: &Input) -> Result<(), String> {
    match value {
        Input::Variable(name) => named(name, "variable").map(|_| ()),
        Input::Enum(value) if ["true", "false", "null"].contains(&value.as_str()) => {
            Err(format!("GraphQL takes no enum value named {value}"))
        }
        Input::Enum(value) => named(value, "enum value").map(|_| ()),
        Input::List(items) => items.iter().try_for_each(checked_input),
        Input::Object(fields) => fields.iter().try_for_each(|(name, item)| {
            named(name, "input field")?;
            checked_input(item)
        }),
        Input::Text(_) | Input::Int(_) | Input::Bool(_) => Ok(()),
    }
}

/// The variables `selections`' arguments use, at any depth, each once, in order.
fn used_variables(selections: &[Selection]) -> Vec<String> {
    let mut used = Vec::new();
    for selection in selections {
        let (args, within): (&[(String, Input)], &[Selection]) = match selection {
            Selection::Field(field) => (&field.args, &field.selections),
            Selection::On { selections, .. } => (&[], selections),
        };
        let found = args
            .iter()
            .flat_map(|(_, value)| variables_in(value))
            .chain(used_variables(within));
        for name in found {
            if !used.contains(&name) {
                used.push(name);
            }
        }
    }
    used
}

/// The variables in `value`, an input object's or a list's included.
fn variables_in(value: &Input) -> Vec<String> {
    match value {
        Input::Variable(name) => vec![name.clone()],
        Input::List(items) => items.iter().flat_map(variables_in).collect(),
        Input::Object(fields) => fields
            .iter()
            .flat_map(|(_, item)| variables_in(item))
            .collect(),
        Input::Enum(_) | Input::Text(_) | Input::Int(_) | Input::Bool(_) => Vec::new(),
    }
}

/// `selections` in braces, one a line, indented one level deeper than `depth`.
fn block(selections: &[Selection], depth: usize) -> String {
    let lines: Vec<String> = selections
        .iter()
        .map(|selection| format!("{}{}", INDENT.repeat(depth + 1), line(selection, depth + 1)))
        .collect();
    format!("{{\n{}\n{}}}", lines.join("\n"), INDENT.repeat(depth))
}

/// One selection, from its key on: `p0: repository(owner: "acme", name: "app") { … }`.
fn line(selection: &Selection, depth: usize) -> String {
    match selection {
        Selection::On {
            type_name,
            selections,
        } => format!("... on {type_name} {}", block(selections, depth)),
        Selection::Field(field) => {
            let alias = field
                .alias
                .as_ref()
                .map(|alias| format!("{alias}: "))
                .unwrap_or_default();
            let args = if field.args.is_empty() {
                String::new()
            } else {
                let args: Vec<String> = field
                    .args
                    .iter()
                    .map(|(name, value)| format!("{name}: {}", literal(value)))
                    .collect();
                format!("({})", args.join(", "))
            };
            let body = if field.selections.is_empty() {
                String::new()
            } else {
                format!(" {}", block(&field.selections, depth))
            };
            format!("{alias}{}{args}{body}", field.name)
        }
    }
}

/// `value` as GraphQL text: `"acme/app"`, `118`, `true`, `$login`, `ISSUE`, `[1, 2]`,
/// `{field: PUSHED_AT, direction: DESC}`. Text is escaped as JSON escapes it, which GraphQL reads
/// the same: `say "hi"` → `"say \"hi\""`.
fn literal(value: &Input) -> String {
    match value {
        Input::Variable(name) => format!("${name}"),
        Input::Enum(value) => value.clone(),
        Input::Text(text) => serde_json::Value::from(text.as_str()).to_string(),
        Input::Int(number) => number.to_string(),
        Input::Bool(value) => value.to_string(),
        Input::List(items) => {
            let items: Vec<String> = items.iter().map(literal).collect();
            format!("[{}]", items.join(", "))
        }
        Input::Object(fields) => {
            let fields: Vec<String> = fields
                .iter()
                .map(|(name, item)| format!("{name}: {}", literal(item)))
                .collect();
            format!("{{{}}}", fields.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_a_query_with_its_variables_aliases_unions_and_fragments() {
        let owner = Fragment::on("Repository").field("owner", |owner| owner.select(["login"]));
        let query = Query::named("Search")
            .variable("q", "String!")
            .variable("after", "String")
            .field("search", |search| {
                search
                    .args([
                        ("type", enumeration("ISSUE")),
                        ("query", variable("q")),
                        ("first", 20.into()),
                        ("after", variable("after")),
                    ])
                    .field("nodes", |nodes| {
                        nodes.on("PullRequest", |pull| {
                            pull.select(["number"])
                                .field("repository", |repository| repository.include(&owner))
                        })
                    })
            })
            .fields(
                "repository",
                [("p0".to_string(), "app")],
                |repository, name| {
                    repository.args([("owner", "acme".into()), ("name", name.into())])
                },
            );

        assert_eq!(
            query.print().unwrap(),
            "query Search($q: String!, $after: String) {\n\
             \tsearch(type: ISSUE, query: $q, first: 20, after: $after) {\n\
             \t\tnodes {\n\
             \t\t\t... on PullRequest {\n\
             \t\t\t\tnumber\n\
             \t\t\t\trepository {\n\
             \t\t\t\t\towner {\n\
             \t\t\t\t\t\tlogin\n\
             \t\t\t\t\t}\n\
             \t\t\t\t}\n\
             \t\t\t}\n\
             \t\t}\n\
             \t}\n\
             \tp0: repository(owner: \"acme\", name: \"app\")\n\
             }"
        );
    }

    #[test]
    fn prints_text_lists_and_input_objects_as_literals() {
        let order = Input::Object(vec![
            ("field".to_string(), enumeration("PUSHED_AT")),
            ("direction".to_string(), enumeration("DESC")),
        ]);
        let query = Query::named("Q").field("repositories", |repositories| {
            repositories
                .args([
                    ("orderBy", order),
                    ("affiliations", Input::List(vec![enumeration("OWNER")])),
                    ("expression", "say \"hi\"".into()),
                    ("isFork", false.into()),
                ])
                .select(["totalCount"])
        });

        assert!(query.print().unwrap().contains(
            "repositories(orderBy: {field: PUSHED_AT, direction: DESC}, affiliations: [OWNER], \
             expression: \"say \\\"hi\\\"\", isFork: false) {"
        ));
    }

    #[test]
    fn refuses_a_query_graphql_would_not_take() {
        let problem = |query: Query| query.print().unwrap_err();

        assert_eq!(problem(Query::named("Q")), "the query Q selects nothing");
        assert_eq!(
            problem(Query::named("Q").select(["pull request"])),
            "GraphQL takes no field named \"pull request\""
        );
        assert_eq!(
            problem(Query::named("Q").select(["login", "login"])),
            "two fields answer under login; give one an alias"
        );
        assert_eq!(
            problem(
                Query::named("Q").field("user", |user| user.args([("login", variable("login"))]))
            ),
            "the variable login is used but not declared"
        );
        assert_eq!(
            problem(
                Query::named("Q")
                    .variable("login", "String!")
                    .select(["viewer"])
            ),
            "the variable login is declared but not used"
        );
        assert_eq!(
            problem(
                Query::named("Q")
                    .variable("a", "Int")
                    .variable("a", "Int")
                    .field("f", |f| f.args([("a", variable("a"))]))
            ),
            "the variable a is declared twice"
        );
        assert_eq!(
            problem(Query::named("Q").field("f", |f| f.args([("state", enumeration("true"))]))),
            "GraphQL takes no enum value named true"
        );
        assert_eq!(
            problem(
                Query::named("Q")
                    .variable("a", "[[ID]]")
                    .field("f", |f| f.args([("a", variable("a"))]))
            ),
            "GraphQL takes no variable type [[ID]]"
        );
    }

    #[test]
    fn reads_graphql_variable_types() {
        for type_name in ["String", "String!", "[ID]", "[ID!]", "[ID!]!", "_Any"] {
            assert!(is_type(type_name), "{type_name}");
        }
        for type_name in ["", "!", "String!!", "[[ID]]", "[ID", "1D", "a b"] {
            assert!(!is_type(type_name), "{type_name}");
        }
    }
}
