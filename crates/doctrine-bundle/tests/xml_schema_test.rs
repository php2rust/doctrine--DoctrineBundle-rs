//! `XMLSchemaTest`: upstream's XML configurations against
//! `config/schema/doctrine-1.0.xsd`.
//!
//! `importNode($element)` without `$deep` copies the element and its
//! attributes, not its children. The document the test validates (a
//! `config` element with that copy) is written as XML and parsed.
//!
//! Upstream: doctrine/doctrine-bundle tests/DependencyInjection/XMLSchemaTest.php

use std::fmt::Write as _;
use std::fs;

use php2rust_dom::{Document, LoadOptions, NodeId, load_xml, schema_validate_source};

use crate::di_support::dir;

const XMLNS: &str = "http://symfony.com/schema/dic/doctrine";

/// `$dom->loadXML($source)`.
fn load(source: &[u8]) -> Document {
    load_xml(source, LoadOptions::default())
        .unwrap()
        .document
        .unwrap()
}

/// `$dom->getElementsByTagNameNS($xmlns, $name)->item(0)`.
fn first_element(dom: &Document, name: &str) -> Option<NodeId> {
    let root = dom.document_element()?;
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if dom.local_name(node) == Some(name) && dom.namespace_uri(node) == Some(XMLNS) {
            return Some(node);
        }
        stack.extend(dom.children(node).iter().rev());
    }
    None
}

/// `$text` as an attribute's value.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// The `config` element with a shallow copy of `element`.
fn config_with(dom: &Document, element: NodeId) -> Document {
    let mut attributes = String::new();
    for (i, attribute) in dom.attributes(element).iter().enumerate() {
        let value = escape(&attribute.value);
        match &attribute.namespace_uri {
            Some(uri) => write!(
                attributes,
                " xmlns:a{i}=\"{uri}\" a{i}:{}=\"{value}\"",
                attribute.local_name
            ),
            None => write!(attributes, " {}=\"{value}\"", attribute.name),
        }
        .unwrap();
    }
    let name = dom.local_name(element).unwrap();
    load(format!("<config xmlns=\"{XMLNS}\"><{name}{attributes}/></config>").as_bytes())
}

#[test]
#[ignore = "php2rust-dom has no xsd:all and no complexContent extension with content, which the schema uses"]
fn testValidateSchema() {
    let Some(dir) = dir() else {
        return;
    };
    let schema = fs::read(format!("{dir}/../../config/schema/doctrine-1.0.xsd")).unwrap();
    // dataValidateSchemaFiles()
    let mut files: Vec<_> = fs::read_dir(format!("{dir}/Fixtures/config/xml"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "xml"))
        .collect();
    files.sort();
    assert_ne!(files.len(), 0);

    for file in files {
        let dom = load(&fs::read(&file).unwrap());
        let mut found = false;
        for name in ["dbal", "orm"] {
            let Some(element) = first_element(&dom, name) else {
                continue;
            };
            let validation =
                schema_validate_source(&config_with(&dom, element), &schema, &mut |_| None, None)
                    .unwrap();
            assert!(
                validation.valid,
                "DoctrineBundle Dependency Injection XMLSchema did not validate this XML instance: {}: {:?}",
                file.display(),
                validation.errors
            );
            found = true;
        }
        assert!(
            found,
            "Neither <doctrine:orm> nor <doctrine:dbal> elements found in {}",
            file.display()
        );
    }
}
