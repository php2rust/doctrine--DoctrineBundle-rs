//! Port of `Middleware\BacktraceDebugDataHolder`: the bridge's
//! `DebugDataHolder`, with the backtrace of each query of the connections
//! it is given.
//!
//! The class extends the bridge's `DebugDataHolder`, a struct here: the
//! holder keeps one ([`BacktraceDebugDataHolder::parent`]), which the
//! bridge's debug middleware records into, and [`super::DebugMiddleware`]
//! takes the backtraces where the bridge's middleware adds the queries.
//!
//! `debug_backtrace(DEBUG_BACKTRACE_IGNORE_ARGS)` is the running thread's
//! stack (the `backtrace` crate), innermost first, as PHP frames: each
//! has the `function` it is in, its `class` when the function is a method
//! (the Rust type path, which `std::any::type_name()` gives), and the
//! `file` and `line` it was called from, when the debug information has
//! them. A function's name is the Rust one; an `async` function is its
//! own frame (its `{{closure}}` part is dropped). Frames without a symbol
//! are left out, and there is no `type` (Rust has no `->`/`::` call
//! distinction to give). The path of a function comes from its crate's
//! debug information (`debug = "limited"` or more): with line tables
//! only, a frame has the function's name and no class.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project;
//! distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle src/Middleware/BacktraceDebugDataHolder.php

#![expect(
    clippy::disallowed_types,
    reason = "the parent holder is shared with the bridge's middleware (Arc), as PHP shares the object"
)]

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use php2rs_compatibility_tools::value::{Key, PhpArray, Value};
use symfony_doctrine_bridge::middleware::debug::{DebugDataHolder, Query};

/// `class BacktraceDebugDataHolder extends DebugDataHolder`.
#[derive(Debug)]
pub struct BacktraceDebugDataHolder {
    parent: Arc<DebugDataHolder>,
    conn_with_backtraces: Vec<String>,
    /// `array<string, array<int|string, mixed>[]>`, by connection.
    backtraces: Mutex<Vec<(String, Vec<Value>)>>,
}

#[expect(
    clippy::disallowed_methods,
    reason = "a panic in another thread leaves the data usable, as PHP has no poisoning"
)]
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl BacktraceDebugDataHolder {
    /// `BacktraceDebugDataHolder::class`.
    pub const CLASS: &'static str =
        "Doctrine\\Bundle\\DoctrineBundle\\Middleware\\BacktraceDebugDataHolder";

    /// `new BacktraceDebugDataHolder($connWithBacktraces)`.
    #[must_use]
    pub fn new(conn_with_backtraces: Vec<String>) -> Self {
        Self {
            parent: Arc::new(DebugDataHolder::new()),
            conn_with_backtraces,
            backtraces: Mutex::new(Vec::new()),
        }
    }

    /// The `DebugDataHolder` this holder extends.
    #[must_use]
    pub const fn parent(&self) -> &Arc<DebugDataHolder> {
        &self.parent
    }

    fn backtraces(&self) -> MutexGuard<'_, Vec<(String, Vec<Value>)>> {
        lock(&self.backtraces)
    }

    /// `reset()`.
    pub fn reset(&self) {
        self.parent.reset();

        self.backtraces().clear();
    }

    /// `addQuery($connectionName, $query)`.
    #[inline(never)]
    pub fn add_query(&self, connection_name: &str, query: &Query) {
        self.parent.add_query(connection_name, query);

        self.add_backtrace(connection_name, "add_query");
    }

    /// The backtrace part of `addQuery()`, for a query the parent holder
    /// got from the bridge's middleware: [`super::DebugMiddleware`] calls
    /// it where the bridge's middleware calls `addQuery()`.
    #[inline(never)]
    pub(crate) fn add_query_backtrace(&self, connection_name: &str) {
        self.add_backtrace(connection_name, "add_query_backtrace");
    }

    /// Whether the queries of this connection get a backtrace.
    pub(crate) fn collects_backtraces(&self, connection_name: &str) -> bool {
        self.conn_with_backtraces
            .iter()
            .any(|name| name == connection_name)
    }

    #[inline(never)]
    fn add_backtrace(&self, connection_name: &str, method: &str) {
        if !self.collects_backtraces(connection_name) {
            return;
        }

        // array_slice to skip middleware calls in the trace
        let backtrace = debug_backtrace(method);
        let mut backtraces = self.backtraces();
        if let Some((_, list)) = backtraces
            .iter_mut()
            .find(|(name, _)| name == connection_name)
        {
            list.push(backtrace);
        } else {
            backtraces.push((connection_name.to_owned(), vec![backtrace]));
        }
    }

    /// `getData()`.
    #[must_use]
    pub fn get_data(&self) -> PhpArray {
        let mut data_with_backtraces = PhpArray::new();

        let data = self.parent.get_data();
        for (connection_name, data_for_conn) in data.iter() {
            let Value::Array(data_for_conn) = data_for_conn else {
                continue;
            };
            data_with_backtraces.insert(
                connection_name.clone(),
                Value::Array(self.get_data_for_connection(connection_name, data_for_conn)),
            );
        }

        data_with_backtraces
    }

    /// `getDataForConnection($connectionName, $dataForConn)`.
    fn get_data_for_connection(&self, connection_name: &Key, data_for_conn: &PhpArray) -> PhpArray {
        PhpArray::list(data_for_conn.iter().enumerate().map(|(idx, (_, record))| {
            self.add_backtraces_if_available(connection_name, record, idx)
        }))
    }

    /// `addBacktracesIfAvailable($connectionName, $record, $idx)`.
    fn add_backtraces_if_available(
        &self,
        connection_name: &Key,
        record: &Value,
        idx: usize,
    ) -> Value {
        let name = key_string(connection_name);
        let Some(backtrace) = self
            .backtraces()
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, list)| list.get(idx).cloned().unwrap_or(Value::Null))
        else {
            return record.clone();
        };

        let Value::Array(record) = record else {
            return record.clone();
        };
        let mut record = record.clone();
        record.insert("backtrace", backtrace);

        Value::Array(record)
    }
}

fn key_string(key: &Key) -> String {
    match key {
        Key::Str(name) => name.to_string_lossy().into_owned(),
        Key::Int(name) => name.to_string(),
    }
}

/// A frame of the Rust stack: its symbol, and where it is in its file.
struct Frame {
    name: String,
    file: Option<String>,
    line: Option<u32>,
}

/// `array_slice(debug_backtrace(DEBUG_BACKTRACE_IGNORE_ARGS), 2)` in the
/// holder's `method`: the frames after that method's and its caller's.
fn debug_backtrace(method: &str) -> Value {
    let trace = backtrace::Backtrace::new();
    let frames: Vec<Frame> = trace
        .frames()
        .iter()
        .flat_map(backtrace::BacktraceFrame::symbols)
        .filter_map(|symbol| {
            Some(Frame {
                name: format!("{:#}", symbol.name()?),
                file: symbol.filename().map(|file| file.display().to_string()),
                line: symbol.lineno(),
            })
        })
        .collect();

    // debug_backtrace()[0] is the frame of the method
    let start = frames
        .iter()
        .position(|frame| {
            let (class, function) = class_and_function(&frame.name);
            function == method
                && class.is_some_and(|class| class.ends_with("BacktraceDebugDataHolder"))
        })
        .map_or(frames.len(), |index| index + 2);

    let list = (start..frames.len()).map(|index| {
        let (class, function) = class_and_function(&frames[index].name);
        let mut frame = PhpArray::new();
        // A PHP frame has the place it was called from: the caller's.
        if let Some(caller) = frames.get(index + 1) {
            if let Some(file) = &caller.file {
                frame.insert("file", Value::string(file.as_str()));
            }
            if let Some(line) = caller.line {
                frame.insert("line", Value::Int(i64::from(line)));
            }
        }
        frame.insert("function", Value::string(function.as_str()));
        if let Some(class) = class {
            frame.insert("class", Value::string(class.as_str()));
        }
        Value::Array(frame)
    });

    Value::Array(PhpArray::list(list))
}

/// The class and the function of a demangled Rust symbol: the function
/// is its last path segment (an `async` function's `{{closure}}` is
/// dropped), the class the path before it when that names a type
/// (`<T as Trait>` names `T`; a path whose last segment is not
/// capitalized is a module: a plain function has no class).
fn class_and_function(symbol: &str) -> (Option<String>, String) {
    let mut name = symbol;
    while let Some(index) = last_separator(name) {
        if name[index + 2..].starts_with('{') {
            name = &name[..index];
        } else {
            break;
        }
    }

    let Some(index) = last_separator(name) else {
        return (None, name.to_owned());
    };
    let function = name[index + 2..].to_owned();
    let mut class = &name[..index];
    if let Some(inner) = class.strip_prefix('<').and_then(|c| c.strip_suffix('>')) {
        class = inner.split(" as ").next().unwrap_or(inner);
    }
    let base = class.split('<').next().unwrap_or(class);
    let last = last_separator(base).map_or(base, |index| &base[index + 2..]);
    let is_type = last.chars().next().is_some_and(char::is_uppercase);

    (is_type.then(|| class.to_owned()), function)
}

/// The byte index of the last `::` of a path that is not inside `<...>`.
fn last_separator(path: &str) -> Option<usize> {
    let bytes = path.as_bytes();
    let mut depth = 0_usize;
    let mut found = None;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'<' => depth += 1,
            // not the `->` of a function type
            b'>' if index == 0 || bytes[index - 1] != b'-' => depth = depth.saturating_sub(1),
            b':' if depth == 0 && bytes.get(index + 1) == Some(&b':') => {
                found = Some(index);
                index += 1;
            }
            _ => {}
        }
        index += 1;
    }
    found
}
