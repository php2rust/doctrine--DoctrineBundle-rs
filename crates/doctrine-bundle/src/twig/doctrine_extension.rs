//! Port of Doctrine\Bundle\DoctrineBundle\Twig\DoctrineExtension: the
//! `doctrine_prettify_sql`, `doctrine_format_sql` and
//! `doctrine_replace_query_parameters` filters of the profiler's
//! templates.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Twig/DoctrineExtension.php

use std::any::Any;
use std::fmt::Write as _;
use std::str;

use php2rs_compatibility_tools::value::{Key, PhpArray, PhpString, Thrown, Value};
use php2rs_doctrine_sql_formatter::{Highlight, HtmlHighlighter, NullHighlighter, SqlFormatter};
use symfony_var_dumper::cloner::data::Data;
use twig::error::Error;
use twig::extension::Extension;
use twig::interpreter::functions::NamedFunction;
use twig::runtime::{Call, R};
use twig::{TwigCallable, named_functions};

mod definition;

/// `class DoctrineExtension extends AbstractExtension`.
#[derive(Debug, Default, Clone, Copy)]
pub struct DoctrineExtension;

impl DoctrineExtension {
    /// `DoctrineExtension::class`.
    pub const CLASS: &'static str = definition::CLASS;

    /// `escapeFunction($parameter)`: escape parameters of a SQL query.
    #[must_use]
    pub fn escape_function(parameter: &Value) -> Value {
        match parameter {
            Value::String(s) => {
                if str::from_utf8(s.as_bytes()).is_err() {
                    let hex = s.as_bytes().iter().fold(String::new(), |mut hex, b| {
                        let _ = write!(hex, "{b:02X}");
                        hex
                    });
                    Value::from(format!("0x{hex}"))
                } else {
                    let mut quoted = b"'".to_vec();
                    quoted.extend(addslashes(s.as_bytes()));
                    quoted.push(b'\'');
                    Value::String(PhpString::from(quoted))
                }
            }
            Value::Array(array) => {
                let parts: Vec<Vec<u8>> = array
                    .values()
                    .map(|value| string_of(&Self::escape_function(value)))
                    .collect();
                let joined = parts.join(&b", "[..]);
                if joined.is_empty() {
                    Value::from("NULL")
                } else {
                    Value::String(PhpString::from(joined))
                }
            }
            Value::Null => Value::from("NULL"),
            Value::Bool(b) => Value::from(if *b { "1" } else { "0" }),
            Value::Object(_) => parameter.to_php_string_or_stringable().map_or_else(
                || parameter.clone(),
                |s| Value::String(PhpString::from(addslashes(s.as_bytes()))),
            ),
            other => other.clone(),
        }
    }

    /// `replaceQueryParameters($query, $parameters)`: a query with the
    /// parameters replaced.
    #[must_use]
    pub fn replace_query_parameters(query: &[u8], parameters: &PhpArray) -> Vec<u8> {
        let all_int = parameters.keys().all(|key| matches!(key, Key::Int(_)));
        let parameters = if all_int {
            let mut values = PhpArray::new();
            for value in parameters.values() {
                let _ = values.push(value.clone());
            }
            values
        } else {
            parameters.clone()
        };

        let mut i: i64 = 0;
        let mut result = Vec::with_capacity(query.len());
        let mut pos = 0;
        // '/(?<!\?)\?(?!\?)|(?<!:)(:[a-z0-9_]+)/i'
        while pos < query.len() {
            let byte = query[pos];
            let previous = pos.checked_sub(1).map(|p| query[p]);
            let matched_len =
                if byte == b'?' && previous != Some(b'?') && query.get(pos + 1) != Some(&b'?') {
                    Some(1)
                } else if byte == b':' && previous != Some(b':') {
                    let name = query[pos + 1..]
                        .iter()
                        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                        .count();
                    (name > 0).then_some(name + 1)
                } else {
                    None
                };
            let Some(len) = matched_len else {
                result.push(byte);
                pos += 1;
                continue;
            };
            let matched = &query[pos..pos + len];
            let key = Key::from(PhpString::from(matched[1..].to_vec()));
            let value = parameters
                .get(&Key::Int(i))
                .or_else(|| parameters.get(&key))
                .cloned();
            match value {
                None => result.extend_from_slice(matched),
                Some(value) => {
                    i += 1;
                    result.extend(string_of(&Self::escape_function(&value)));
                }
            }
            pos += len;
        }
        result
    }

    /// `prettifySql($sql)`: the SQL with syntax highlighting.
    #[must_use]
    pub fn prettify_sql(sql: &[u8]) -> PhpString {
        sql_formatter(true).highlight(sql)
    }

    /// `formatSql($sql, $highlight)`.
    ///
    /// # Errors
    ///
    /// The `ValueError` of `SqlFormatter::format()`.
    pub fn format_sql(sql: &[u8], highlight: bool) -> Result<PhpString, Thrown> {
        sql_formatter(highlight).format(sql)
    }
}

/// `setUpSqlFormatter($highlight)`.
fn sql_formatter(highlight: bool) -> SqlFormatter {
    if !highlight {
        return SqlFormatter::new(NullHighlighter);
    }

    let attributes = [
        (Highlight::Pre, "highlight highlight-sql"),
        (Highlight::Quote, "string"),
        (Highlight::BacktickQuote, "string"),
        (Highlight::Reserved, "keyword"),
        (Highlight::Boundary, "symbol"),
        (Highlight::Number, "number"),
        (Highlight::Word, "word"),
        (Highlight::Error, "error"),
        (Highlight::Comment, "comment"),
        (Highlight::Variable, "variable"),
    ]
    .map(|(highlight, class)| (highlight, format!("class=\"{class}\"")));
    SqlFormatter::new(HtmlHighlighter::new(attributes, true))
}

/// `addslashes()`: a backslash before `'`, `"`, `\` and NUL (as `\0`).
fn addslashes(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'\'' | b'"' | b'\\' => {
                out.push(b'\\');
                out.push(b);
            }
            0 => out.extend_from_slice(b"\\0"),
            _ => out.push(b),
        }
    }
    out
}

/// `(string) $value`.
fn string_of(value: &Value) -> Vec<u8> {
    value
        .to_php_string()
        .map_or_default(|s| s.as_bytes().to_vec())
}

impl Extension for DoctrineExtension {
    fn name(&self) -> &str {
        Self::CLASS
    }

    fn named_functions(&self) -> &'static [NamedFunction] {
        named_functions!(
            "crate::twig::doctrine_extension",
            crate::twig::doctrine_extension,
            [prettify_sql, format_sql, replace_query_parameters]
        )
    }

    fn filters(&self) -> Vec<TwigCallable> {
        definition::filters()
    }

    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
}

/// `string $sql`, the first argument of a filter.
fn sql(arguments: &[Value]) -> Vec<u8> {
    arguments.first().map_or_default(string_of)
}

/// The `doctrine_prettify_sql` filter.
#[expect(
    clippy::needless_pass_by_value,
    clippy::unnecessary_wraps,
    reason = "the twig filter signature"
)]
pub fn prettify_sql(_: &Call<'_>, arguments: Vec<Value>) -> R {
    Ok(Value::String(DoctrineExtension::prettify_sql(&sql(
        &arguments,
    ))))
}

/// The `doctrine_format_sql` filter.
#[expect(clippy::needless_pass_by_value, reason = "the twig filter signature")]
pub fn format_sql(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let highlight = arguments.get(1).is_some_and(Value::is_truthy);
    DoctrineExtension::format_sql(&sql(&arguments), highlight)
        .map(Value::String)
        .map_err(|thrown| Error::exception(&thrown.class, thrown.message.as_bytes()))
}

/// The `doctrine_replace_query_parameters` filter.
#[expect(clippy::needless_pass_by_value, reason = "the twig filter signature")]
pub fn replace_query_parameters(_: &Call<'_>, arguments: Vec<Value>) -> R {
    let query = arguments.first().map_or_default(string_of);
    let data = arguments
        .get(1)
        .and_then(Data::from_value)
        .map(|data| data.get_value(true));
    let Some(Value::Array(parameters)) = data.as_ref().or_else(|| arguments.get(1)) else {
        return Err(Error::exception(
            "TypeError",
            format!(
                "{}::replaceQueryParameters(): Argument #2 ($parameters) must be of type Symfony\\Component\\VarDumper\\Cloner\\Data|array",
                DoctrineExtension::CLASS
            ),
        ));
    };
    Ok(Value::String(PhpString::from(
        DoctrineExtension::replace_query_parameters(&query, parameters),
    )))
}
