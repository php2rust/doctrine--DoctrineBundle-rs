//! `XMLSchemaTest`: the `<doctrine:dbal>` and `<doctrine:orm>` elements of
//! each XML fixture validate against `config/schema/doctrine-1.0.xsd`.
//!
//! php2rust-dom's documents are read-only, so `importNode()` (shallow: the
//! element and its attributes) under a new `<config>` element is built as
//! the source of that document, then loaded. The data sets
//! (`dataValidateSchemaFiles()`) are the fixtures, in file-name order.
//!
//! `DoctrineBundle` source copyright (c) Fabien Potencier, Doctrine Project; distributed under MIT.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/XMLSchemaTest.php

use std::fmt::Write as _;

use php2rust_dom::{Document, LoadOptions, NodeId, NodeType, load_xml, schema_validate_source};

use crate::di_support::dir;

/// `http://symfony.com/schema/dic/doctrine`.
const XMLNS: &str = "http://symfony.com/schema/dic/doctrine";

/// `dataValidateSchemaFiles()`: the `.xml` files of
/// `Fixtures/config/xml`, by name.
fn data_validate_schema_files(dir: &str) -> Vec<(String, String)> {
    let mut schema_files: Vec<(String, String)> =
        std::fs::read_dir(format!("{dir}/Fixtures/config/xml"))
            .expect("Fixtures/config/xml")
            .filter_map(Result::ok)
            .filter(|element| element.path().is_file())
            .filter_map(|element| {
                let name = element.file_name().to_string_lossy().into_owned();
                let path = element.path().to_string_lossy().into_owned();
                name.ends_with(".xml").then_some((name, path))
            })
            .collect();
    schema_files.sort();
    schema_files
}

/// `$dom->getElementsByTagNameNS($xmlns, $name)`: the elements under `id`,
/// in document order.
fn elements_by_tag_name_ns(dom: &Document, id: NodeId, name: &str, found: &mut Vec<NodeId>) {
    for &child in dom.children(id) {
        if dom.node_type(child) != NodeType::Element {
            continue;
        }

        if dom.namespace_uri(child) == Some(XMLNS) && dom.local_name(child) == Some(name) {
            found.push(child);
        }
        elements_by_tag_name_ns(dom, child, name, found);
    }
}

/// An attribute value, escaped for a double-quoted attribute.
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('\t', "&#9;")
        .replace('\n', "&#10;")
        .replace('\r', "&#13;")
}

/// `$dom->importNode($element)` appended to `createElementNS($xmlns,
/// 'config')`: the source of that document.
fn imported(dom: &Document, element: NodeId) -> String {
    let mut source = format!("<config xmlns=\"{XMLNS}\"><{}", dom.local_name(element).unwrap_or_default());
    let mut prefixes = Vec::new();
    for attribute in dom.attributes(element) {
        if let (Some(prefix), Some(uri)) = (&attribute.prefix, &attribute.namespace_uri)
            && !prefixes.contains(prefix)
        {
            let _ = write!(source, " xmlns:{prefix}=\"{}\"", escape(uri));
            prefixes.push(prefix.clone());
        }
        let _ = write!(source, " {}=\"{}\"", attribute.name, escape(&attribute.value));
    }
    source.push_str("/></config>");
    source
}

/// `$xmlDom->schemaValidate(__DIR__ . '/../../config/schema/doctrine-1.0.xsd')`.
fn schema_validate(source: &str, schema: &[u8]) -> bool {
    let loaded = load_xml(source.as_bytes(), LoadOptions::default()).expect("loadXML()");
    let document = loaded.document.expect("the imported document");
    schema_validate_source(&document, schema, &mut |_| None, None)
        .expect("a schema php2rust-dom reads")
        .valid
}

#[test]
fn testValidateSchema() {
    let Some(dir) = dir() else {
        return;
    };
    let schema = std::fs::read(format!("{dir}/../../config/schema/doctrine-1.0.xsd"))
        .expect("doctrine-1.0.xsd");

    for (name, file) in data_validate_schema_files(dir) {
        let mut found = false;
        let loaded = load_xml(
            &std::fs::read(&file).expect("the fixture"),
            LoadOptions::default(),
        )
        .expect("load()");
        let dom = loaded.document.expect("the fixture document");
        let root = dom.document_element().expect("the document element");

        for name_ns in ["dbal", "orm"] {
            let mut elements = Vec::new();
            if dom.local_name(root) == Some(name_ns) && dom.namespace_uri(root) == Some(XMLNS) {
                elements.push(root);
            }
            elements_by_tag_name_ns(&dom, root, name_ns, &mut elements);
            let Some(&element) = elements.first() else {
                continue;
            };

            let ret = schema_validate(&imported(&dom, element), &schema);
            assert!(
                ret,
                "{name}: DoctrineBundle Dependency Injection XMLSchema did not validate this XML instance."
            );
            found = true;
        }

        assert!(
            found,
            "{name}: Neither <doctrine:orm> nor <doctrine:dbal> elements found in given XML. Are namespaces configured correctly?"
        );
    }
}
