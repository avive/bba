//! Contract (docs/agent-docs-site-spec.md §8.1): every request, query and response type the route
//! catalog names is a real `bba-proto` wire type with a JSON Schema, so no endpoint is documented
//! with an ad-hoc shape. Also generates every schema once, so a type whose derive cannot produce
//! a schema fails here rather than in the OpenAPI build.

use bba_docgen::catalog::ROUTES;
use bba_docgen::schemas::{lookup, wire_types};
use schemars::generate::SchemaSettings;

#[test]
fn every_catalog_type_names_a_bba_proto_schema() {
    let mut missing = Vec::new();
    for r in ROUTES {
        for (slot, name) in [
            ("request", r.request),
            ("query", r.query),
            ("response", r.response),
        ] {
            if let Some(name) = name
                && lookup(name).is_none()
            {
                missing.push(format!("{} {} {slot}: {name}", r.operation_id, r.path));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "catalog names types with no bba-proto schema (add them to open/tools/bba-docgen/src/schemas.rs):\n  {}",
        missing.join("\n  ")
    );

    let mut generator = SchemaSettings::draft2020_12().into_generator();
    for (name, schema_fn) in wire_types() {
        let schema = schema_fn(&mut generator);
        assert!(
            schema.as_value().is_object(),
            "{name}: schema is not a JSON object"
        );
    }
    assert!(
        generator.definitions().len() >= wire_types().len(),
        "expected a $defs entry for every wire type, got {}",
        generator.definitions().len()
    );
}
