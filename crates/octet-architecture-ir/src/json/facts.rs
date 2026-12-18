use crate::identity::CanonicalJson;

impl CanonicalJson for crate::model::CompilerArchitectureFact {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        match self {
            Self::Module { .. } | Self::Item { .. } | Self::Type { .. } => write_item_fact(self, writer),
            Self::Trait { .. } | Self::Implementation { .. } | Self::Signature { .. } => {
                write_trait_and_signature_fact(self, writer);
            }
            Self::Call { .. } | Self::Constructor { .. } | Self::Effect { .. } => write_call_fact(self, writer),
            Self::Expansion { .. } | Self::Configuration { .. } | Self::TypeShape { .. } => {
                super::analysis::write_shape_fact(self, writer);
            }
            Self::FunctionSafety { .. } | Self::CallArgumentProvenance { .. } => {
                super::analysis::write_flow_fact(self, writer);
            }
        }
    }
}

fn write_item_fact(fact: &crate::model::CompilerArchitectureFact, writer: &mut crate::identity::CanonicalJsonWriter) {
    match fact {
        crate::model::CompilerArchitectureFact::Module {
            fact_id,
            module_path,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "module");
            object.field("fact_id", fact_id);
            object.field("module_path", module_path);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Item {
            fact_id,
            item_id,
            qualified_path,
            item_kind,
            origin_crate,
            visibility,
            signature_id,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "item");
            object.field("fact_id", fact_id);
            object.field("item_id", item_id);
            object.field("qualified_path", qualified_path);
            object.field("item_kind", item_kind);
            object.field("origin_crate", origin_crate);
            object.field("visibility", visibility);
            object.field("signature_id", signature_id);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Type {
            fact_id,
            type_id,
            display,
            definition_path,
            origin_crate,
            type_kind,
        } => writer.write_object(|object| {
            object.field("kind", "type");
            object.field("fact_id", fact_id);
            object.field("type_id", type_id);
            object.field("display", display);
            object.field("definition_path", definition_path);
            object.field("origin_crate", origin_crate);
            object.field("type_kind", type_kind);
        }),
        crate::model::CompilerArchitectureFact::Trait { .. }
        | crate::model::CompilerArchitectureFact::Implementation { .. }
        | crate::model::CompilerArchitectureFact::Signature { .. }
        | crate::model::CompilerArchitectureFact::Call { .. }
        | crate::model::CompilerArchitectureFact::Constructor { .. }
        | crate::model::CompilerArchitectureFact::Effect { .. }
        | crate::model::CompilerArchitectureFact::Expansion { .. }
        | crate::model::CompilerArchitectureFact::Configuration { .. }
        | crate::model::CompilerArchitectureFact::TypeShape { .. }
        | crate::model::CompilerArchitectureFact::FunctionSafety { .. }
        | crate::model::CompilerArchitectureFact::CallArgumentProvenance { .. } => {}
    }
}

fn write_trait_and_signature_fact(
    fact: &crate::model::CompilerArchitectureFact,
    writer: &mut crate::identity::CanonicalJsonWriter,
) {
    match fact {
        crate::model::CompilerArchitectureFact::Trait {
            fact_id,
            trait_id,
            qualified_path,
            origin_crate,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "trait");
            object.field("fact_id", fact_id);
            object.field("trait_id", trait_id);
            object.field("qualified_path", qualified_path);
            object.field("origin_crate", origin_crate);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Implementation {
            fact_id,
            implementation_id,
            trait_id,
            trait_definition,
            self_type_id,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "implementation");
            object.field("fact_id", fact_id);
            object.field("implementation_id", implementation_id);
            object.field("trait_id", trait_id);
            object.field("trait_definition", trait_definition);
            object.field("self_type_id", self_type_id);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Signature {
            fact_id,
            signature_id,
            owner_item_id,
            input_type_ids,
            input_by_reference,
            output_type_id,
            is_public,
        } => writer.write_object(|object| {
            object.field("kind", "signature");
            object.field("fact_id", fact_id);
            object.field("signature_id", signature_id);
            object.field("owner_item_id", owner_item_id);
            object.field("input_type_ids", input_type_ids);
            object.field("input_by_reference", input_by_reference);
            object.field("output_type_id", output_type_id);
            object.field("is_public", is_public);
        }),
        crate::model::CompilerArchitectureFact::Module { .. }
        | crate::model::CompilerArchitectureFact::Item { .. }
        | crate::model::CompilerArchitectureFact::Type { .. }
        | crate::model::CompilerArchitectureFact::Call { .. }
        | crate::model::CompilerArchitectureFact::Constructor { .. }
        | crate::model::CompilerArchitectureFact::Effect { .. }
        | crate::model::CompilerArchitectureFact::Expansion { .. }
        | crate::model::CompilerArchitectureFact::Configuration { .. }
        | crate::model::CompilerArchitectureFact::TypeShape { .. }
        | crate::model::CompilerArchitectureFact::FunctionSafety { .. }
        | crate::model::CompilerArchitectureFact::CallArgumentProvenance { .. } => {}
    }
}

fn write_call_fact(fact: &crate::model::CompilerArchitectureFact, writer: &mut crate::identity::CanonicalJsonWriter) {
    match fact {
        crate::model::CompilerArchitectureFact::Call {
            fact_id,
            caller_item_id,
            callee_item_id,
            resolved_definition,
            dispatch,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "call");
            object.field("fact_id", fact_id);
            object.field("caller_item_id", caller_item_id);
            object.field("callee_item_id", callee_item_id);
            object.field("resolved_definition", resolved_definition);
            object.field("dispatch", dispatch);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Constructor {
            fact_id,
            caller_item_id,
            constructed_type_id,
            constructor_definition,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "constructor");
            object.field("fact_id", fact_id);
            object.field("caller_item_id", caller_item_id);
            object.field("constructed_type_id", constructed_type_id);
            object.field("constructor_definition", constructor_definition);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Effect {
            fact_id,
            caller_item_id,
            capability_family,
            primitive_definition,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "effect");
            object.field("fact_id", fact_id);
            object.field("caller_item_id", caller_item_id);
            object.field("capability_family", capability_family);
            object.field("primitive_definition", primitive_definition);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Module { .. }
        | crate::model::CompilerArchitectureFact::Item { .. }
        | crate::model::CompilerArchitectureFact::Type { .. }
        | crate::model::CompilerArchitectureFact::Trait { .. }
        | crate::model::CompilerArchitectureFact::Implementation { .. }
        | crate::model::CompilerArchitectureFact::Signature { .. }
        | crate::model::CompilerArchitectureFact::Expansion { .. }
        | crate::model::CompilerArchitectureFact::Configuration { .. }
        | crate::model::CompilerArchitectureFact::TypeShape { .. }
        | crate::model::CompilerArchitectureFact::FunctionSafety { .. }
        | crate::model::CompilerArchitectureFact::CallArgumentProvenance { .. } => {}
    }
}
