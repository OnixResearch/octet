mod analysis;
mod facts;

use crate::identity::CanonicalJson;

impl CanonicalJson for crate::model::CompilerArchitectureRole {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::DomainCore => "domain-core",
            Self::ApplicationShell => "application-shell",
            Self::InboundAdapter => "inbound-adapter",
            Self::OutboundAdapter => "outbound-adapter",
            Self::CompositionRoot => "composition-root",
            Self::Test => "test",
            Self::Generated => "generated",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::CompilationUnit {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let Self {
            unit_id,
            package_name,
            package_version,
            target_name,
            target_kind,
            source_path,
            crate_types,
            target_triple,
            features,
            default_features,
            role,
            toolchain_blake3,
            collector_blake3,
            policy_blake3,
            source_blake3,
            invocation_blake3,
        } = self;
        writer.write_object(|object| {
            object.field("unit_id", unit_id);
            object.field("package_name", package_name);
            object.field("package_version", package_version);
            object.field("target_name", target_name);
            object.field("target_kind", target_kind);
            object.field("source_path", source_path);
            object.field("crate_types", crate_types);
            object.field("target_triple", target_triple);
            object.field("features", features);
            object.field("default_features", default_features);
            object.field("role", role);
            object.field("toolchain_blake3", toolchain_blake3);
            object.field("collector_blake3", collector_blake3);
            object.field("policy_blake3", policy_blake3);
            object.field("source_blake3", source_blake3);
            object.field("invocation_blake3", invocation_blake3);
        });
    }
}

impl CanonicalJson for crate::model::SourceOrigin {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        match self {
            Self::Workspace { source_path } => writer.write_object(|object| {
                object.field("kind", "workspace");
                object.field("source_path", source_path);
            }),
            Self::ExternalGenerated { provenance_blake3 } => writer.write_object(|object| {
                object.field("kind", "external-generated");
                object.field("provenance_blake3", provenance_blake3);
            }),
        }
    }
}

impl CanonicalJson for crate::model::SourceSpan {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let Self {
            span_id,
            origin,
            byte_start,
            byte_end,
            line_start,
            column_start,
            from_expansion,
        } = self;
        writer.write_object(|object| {
            object.field("span_id", span_id);
            object.field("origin", origin);
            object.field("byte_start", byte_start);
            object.field("byte_end", byte_end);
            object.field("line_start", line_start);
            object.field("column_start", column_start);
            object.field("from_expansion", from_expansion);
        });
    }
}

impl CanonicalJson for crate::model::ItemKind {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Module => "module",
            Self::Function => "function",
            Self::Struct => "struct",
            Self::Enum => "enum",
            Self::Union => "union",
            Self::Trait => "trait",
            Self::TypeAlias => "type-alias",
            Self::Implementation => "implementation",
            Self::Constant => "constant",
            Self::Static => "static",
            Self::Foreign => "foreign",
            Self::Other => "other",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::TypeKind {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Primitive => "primitive",
            Self::Adt => "adt",
            Self::Tuple => "tuple",
            Self::Reference => "reference",
            Self::Pointer => "pointer",
            Self::Function => "function",
            Self::TraitObject => "trait-object",
            Self::Opaque => "opaque",
            Self::Generic => "generic",
            Self::Other => "other",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::DispatchKind {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Static => "static",
            Self::Trait => "trait",
            Self::Dynamic => "dynamic",
            Self::Foreign => "foreign",
            Self::Intrinsic => "intrinsic",
            Self::Unknown => "unknown",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::CapabilityFamily {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Time => "time",
            Self::Randomness => "randomness",
            Self::Filesystem => "filesystem",
            Self::Network => "network",
            Self::Process => "process",
            Self::Environment => "environment",
            Self::Secrets => "secrets",
            Self::UnsafeCode => "unsafe-code",
            Self::GlobalState => "global-state",
            Self::Concurrency => "concurrency",
            Self::Observability => "observability",
            Self::Ffi => "ffi",
            Self::Allocation => "allocation",
            Self::Unknown => "unknown",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::ValueProvenanceStatus {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Exact => "exact",
            Self::Merged => "merged",
            Self::Unknown => "unknown",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::UnknownFactKind {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::AmbiguousTraitDispatch => "ambiguous-trait-dispatch",
            Self::DynamicDispatch => "dynamic-dispatch",
            Self::Ffi => "ffi",
            Self::UnsupportedExpansion => "unsupported-expansion",
            Self::OpaqueGeneratedCode => "opaque-generated-code",
            Self::MissingBody => "missing-body",
            Self::UnresolvedDefinition => "unresolved-definition",
            Self::UnsupportedCompilerShape => "unsupported-compiler-shape",
            Self::AmbiguousValueProvenance => "ambiguous-value-provenance",
            Self::MissingValueProvenance => "missing-value-provenance",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::CollectionStatus {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Complete => "complete",
            Self::Incomplete => "incomplete",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::CoverageStatus {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let label = match self {
            Self::Complete => "complete",
            Self::Incomplete => "incomplete",
        };
        writer.write_str(label);
    }
}

impl CanonicalJson for crate::model::UnknownCompilerFact {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let Self {
            unknown_id,
            kind,
            owner_item_id,
            target_identity,
            span_id,
            detail,
        } = self;
        writer.write_object(|object| {
            object.field("unknown_id", unknown_id);
            object.field("kind", kind);
            object.field("owner_item_id", owner_item_id);
            object.field("target_identity", target_identity);
            object.field("span_id", span_id);
            object.field("detail", detail);
        });
    }
}

impl CanonicalJson for crate::model::UnitFactMembership {
    fn write_canonical_json(&self, writer: &mut crate::identity::CanonicalJsonWriter) {
        let Self {
            unit_id,
            fact_ids,
            unknown_ids,
        } = self;
        writer.write_object(|object| {
            object.field("unit_id", unit_id);
            object.field("fact_ids", fact_ids);
            object.field("unknown_ids", unknown_ids);
        });
    }
}
