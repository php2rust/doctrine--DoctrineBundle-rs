//! Compiles the bundle's views (`resources/views`, as `@Doctrine/...`)
//! into `views.rs`.
//!
//! The profiler's panel (`Collector/db.html.twig`) calls the functions and
//! filters of symfony/web-profiler-bundle: it is compiled with the feature
//! `web-profiler`.
//!
//! Upstream: none

use std::error::Error;
use std::path::Path;
use std::{env, fs, io, thread};

use twig::{Environment, compiler};

/// The views that need no function or filter of an extension.
const VIEWS: [&str; 3] = [
    "Collector/database.svg",
    "Collector/explain.html.twig",
    "Collector/icon.svg",
];

#[cfg(feature = "web-profiler")]
#[path = "src/twig/doctrine_extension/definition.rs"]
mod definition;

#[cfg(feature = "web-profiler")]
mod panel {
    #![expect(
        clippy::disallowed_types,
        reason = "twig's Environment takes its extensions as Rc, as PHP shares them"
    )]

    use std::rc::Rc;

    use symfony_routing::request_context::RequestContext;
    use symfony_routing::route_collection::RouteCollection;
    use symfony_routing::url_generator::UrlGenerator;
    use symfony_twig_bridge::extension::{HttpKernelExtension, RoutingExtension};
    use symfony_web_profiler_bundle::profiler::code_extension::{CodeExtension, FileLinkFormat};
    use symfony_web_profiler_bundle::twig::web_profiler_extension::WebProfilerExtension;
    use twig::TwigCallable;
    use twig::extension::Extension;

    use super::definition;

    pub const VIEW: &str = "Collector/db.html.twig";

    /// The bundle's extension, as the compiler sees it.
    struct DoctrineExtension;

    impl Extension for DoctrineExtension {
        fn name(&self) -> &'static str {
            definition::CLASS
        }

        fn filters(&self) -> Vec<TwigCallable> {
            definition::filters()
        }
    }

    /// What the compiler reads of the extensions is their functions and
    /// filters: the generator is never called.
    pub fn extensions() -> Vec<Rc<dyn Extension>> {
        let generator = UrlGenerator::new(
            RouteCollection::default(),
            RequestContext::default(),
            None,
            None,
        );
        vec![
            Rc::new(DoctrineExtension),
            Rc::new(CodeExtension::new(FileLinkFormat::None, b"", "")),
            Rc::new(WebProfilerExtension::new(None)),
            Rc::new(RoutingExtension::new(Box::new(generator))),
            Rc::new(HttpKernelExtension),
        ]
    }
}

/// The compiler recurses over the panel's syntax tree: deeper than the
/// 1 MiB stack that Windows gives a main thread.
const STACK_SIZE: usize = 64 * 1024 * 1024;

type AnyError = Box<dyn Error + Send + Sync>;

fn main() -> Result<(), AnyError> {
    thread::Builder::new()
        .stack_size(STACK_SIZE)
        .spawn(compile)?
        .join()
        .map_err(|_| "the compilation of the views panicked")?
}

fn compile() -> Result<(), AnyError> {
    let dir = Path::new("resources/views");
    println!("cargo:rerun-if-changed={}", dir.display());
    println!("cargo:rerun-if-changed=src/twig/doctrine_extension/definition.rs");
    let mut views = VIEWS.to_vec();
    #[cfg(feature = "web-profiler")]
    views.push(panel::VIEW);
    views.sort_unstable();

    let templates = views
        .iter()
        .map(|name| {
            Ok((
                format!("@Doctrine/{name}").into_bytes(),
                fs::read(dir.join(name))?,
            ))
        })
        .collect::<Result<Vec<_>, io::Error>>()?;

    #[cfg(feature = "web-profiler")]
    let extensions = panel::extensions();
    #[cfg(not(feature = "web-profiler"))]
    let extensions = Vec::new();
    let environment = Environment::new(extensions).map_err(|e| e.to_string())?;
    let module =
        compiler::compile_set(&environment, &templates).map_err(|e| format!("views: {e}"))?;
    fs::write(Path::new(&env::var("OUT_DIR")?).join("views.rs"), module)?;
    Ok(())
}
