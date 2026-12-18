pub(super) fn write_shape_fact(
    fact: &crate::model::CompilerArchitectureFact,
    writer: &mut crate::identity::CanonicalJsonWriter,
) {
    match fact {
        crate::model::CompilerArchitectureFact::Expansion {
            fact_id,
            generated_span_id,
            callsite_span_id,
            macro_definition,
        } => writer.write_object(|object| {
            object.field("kind", "expansion");
            object.field("fact_id", fact_id);
            object.field("generated_span_id", generated_span_id);
            object.field("callsite_span_id", callsite_span_id);
            object.field("macro_definition", macro_definition);
        }),
        crate::model::CompilerArchitectureFact::Configuration {
            fact_id,
            predicate,
            active,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "configuration");
            object.field("fact_id", fact_id);
            object.field("predicate", predicate);
            object.field("active", active);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::TypeShape {
            fact_id,
            type_id,
            definition_path,
            field_visibilities,
            field_type_definitions,
            implemented_traits,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "type-shape");
            object.field("fact_id", fact_id);
            object.field("type_id", type_id);
            object.field("definition_path", definition_path);
            object.field("field_visibilities", field_visibilities);
            object.field("field_type_definitions", field_type_definitions);
            object.field("implemented_traits", implemented_traits);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Module { .. }
        | crate::model::CompilerArchitectureFact::Item { .. }
        | crate::model::CompilerArchitectureFact::Type { .. }
        | crate::model::CompilerArchitectureFact::Trait { .. }
        | crate::model::CompilerArchitectureFact::Implementation { .. }
        | crate::model::CompilerArchitectureFact::Signature { .. }
        | crate::model::CompilerArchitectureFact::Call { .. }
        | crate::model::CompilerArchitectureFact::Constructor { .. }
        | crate::model::CompilerArchitectureFact::Effect { .. }
        | crate::model::CompilerArchitectureFact::FunctionSafety { .. }
        | crate::model::CompilerArchitectureFact::CallArgumentProvenance { .. } => {}
    }
}

pub(super) fn write_flow_fact(
    fact: &crate::model::CompilerArchitectureFact,
    writer: &mut crate::identity::CanonicalJsonWriter,
) {
    match fact {
        crate::model::CompilerArchitectureFact::FunctionSafety {
            fact_id,
            item_id,
            qualified_path,
            output_type_id,
            is_unsafe,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "function-safety");
            object.field("fact_id", fact_id);
            object.field("item_id", item_id);
            object.field("qualified_path", qualified_path);
            object.field("output_type_id", output_type_id);
            object.field("is_unsafe", is_unsafe);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::CallArgumentProvenance {
            fact_id,
            caller_item_id,
            callee_definition,
            argument_position,
            argument_type_id,
            origin_definitions,
            status,
            span_id,
        } => writer.write_object(|object| {
            object.field("kind", "call-argument-provenance");
            object.field("fact_id", fact_id);
            object.field("caller_item_id", caller_item_id);
            object.field("callee_definition", callee_definition);
            object.field("argument_position", argument_position);
            object.field("argument_type_id", argument_type_id);
            object.field("origin_definitions", origin_definitions);
            object.field("status", status);
            object.field("span_id", span_id);
        }),
        crate::model::CompilerArchitectureFact::Module { .. }
        | crate::model::CompilerArchitectureFact::Item { .. }
        | crate::model::CompilerArchitectureFact::Type { .. }
        | crate::model::CompilerArchitectureFact::Trait { .. }
        | crate::model::CompilerArchitectureFact::Implementation { .. }
        | crate::model::CompilerArchitectureFact::Signature { .. }
        | crate::model::CompilerArchitectureFact::Call { .. }
        | crate::model::CompilerArchitectureFact::Constructor { .. }
        | crate::model::CompilerArchitectureFact::Effect { .. }
        | crate::model::CompilerArchitectureFact::Expansion { .. }
        | crate::model::CompilerArchitectureFact::Configuration { .. }
        | crate::model::CompilerArchitectureFact::TypeShape { .. } => {}
    }
}
