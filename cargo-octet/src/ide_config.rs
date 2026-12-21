use std::io::Write;

use serde::Serialize;

use crate::cli::CargoMessageFormat;
use crate::cli::IdeConfigArgs;
use crate::cli::OutputFormat;

pub const IDE_CONFIG_SCHEMA: &str = "octet.ide-config.v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdeEditor {
    RustAnalyzer,
    Vscode,
    Helix,
    Zed,
}

impl IdeEditor {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "rust-analyzer" => Ok(Self::RustAnalyzer),
            "vscode" => Ok(Self::Vscode),
            "helix" => Ok(Self::Helix),
            "zed" => Ok(Self::Zed),
            other => Err(format!(
                "unsupported `--editor` value `{other}`; expected `rust-analyzer`, `vscode`, `helix`, or `zed`"
            )),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RustAnalyzer => "rust-analyzer",
            Self::Vscode => "vscode",
            Self::Helix => "helix",
            Self::Zed => "zed",
        }
    }

    #[must_use]
    pub fn config_format(self) -> &'static str {
        match self {
            Self::Helix => "toml",
            Self::RustAnalyzer | Self::Vscode | Self::Zed => "json",
        }
    }

    #[must_use]
    pub fn target_path(self) -> &'static str {
        match self {
            Self::RustAnalyzer => "rust-analyzer.json",
            Self::Vscode => ".vscode/settings.json",
            Self::Helix => ".helix/languages.toml",
            Self::Zed => ".zed/settings.json",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IdeProfile {
    #[default]
    Robust,
    BoundedSystems,
    DeterministicCore,
    Workspace,
}

impl IdeProfile {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "robust" => Ok(Self::Robust),
            "bounded-systems" => Ok(Self::BoundedSystems),
            "deterministic-core" => Ok(Self::DeterministicCore),
            "workspace" => Ok(Self::Workspace),
            other => Err(format!(
                "unsupported `--profile` value `{other}`; expected `robust`, `bounded-systems`, `deterministic-core`, or `workspace`"
            )),
        }
    }

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Robust => "robust",
            Self::BoundedSystems => "bounded-systems",
            Self::DeterministicCore => "deterministic-core",
            Self::Workspace => "workspace",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IdeConfigDocument {
    pub schema: &'static str,
    pub editor: &'static str,
    pub profile: &'static str,
    pub config_format: &'static str,
    pub target_path: &'static str,
    pub override_command: Vec<String>,
    pub lsp_command: Vec<String>,
    pub snippet: String,
}

#[must_use]
pub fn override_command(profile: IdeProfile) -> Vec<String> {
    let mut command = vec!["cargo".to_owned(), "octet".to_owned(), "check".to_owned()];
    if profile != IdeProfile::Workspace {
        command.push("--profile".to_owned());
        command.push(profile.as_str().to_owned());
    }
    command.push(CargoMessageFormat::JsonDiagnosticRenderedAnsi.cargo_flag().to_owned());
    command
}

#[must_use]
pub fn lsp_command() -> Vec<String> {
    vec!["cargo".to_owned(), "octet".to_owned(), "lsp".to_owned()]
}

pub fn render_editor_snippet(editor: IdeEditor, profile: IdeProfile) -> Result<String, String> {
    let command = override_command(profile);
    match editor {
        IdeEditor::RustAnalyzer => {
            let value = serde_json::json!({
                "check": {
                    "overrideCommand": command,
                }
            });
            let mut rendered = serde_json::to_string_pretty(&value)
                .map_err(|error| format!("serialize rust-analyzer config: {error}"))?;
            rendered.push('\n');
            Ok(rendered)
        }
        IdeEditor::Vscode => {
            let value = serde_json::json!({
                "rust-analyzer.check.overrideCommand": command,
            });
            let mut rendered =
                serde_json::to_string_pretty(&value).map_err(|error| format!("serialize vscode config: {error}"))?;
            rendered.push('\n');
            Ok(rendered)
        }
        IdeEditor::Zed => {
            let value = serde_json::json!({
                "lsp": {
                    "rust-analyzer": {
                        "initialization_options": {
                            "check": {
                                "overrideCommand": command,
                            }
                        }
                    },
                    "octet-lsp": {
                        "binary": {
                            "path": "cargo",
                            "arguments": ["octet", "lsp"]
                        }
                    }
                }
            });
            let mut rendered =
                serde_json::to_string_pretty(&value).map_err(|error| format!("serialize zed config: {error}"))?;
            rendered.push('\n');
            Ok(rendered)
        }
        IdeEditor::Helix => {
            let mut rendered = String::from("[language-server.rust-analyzer.config.check]\noverrideCommand = [\n");
            for arg in &command {
                let encoded =
                    serde_json::to_string(arg).map_err(|error| format!("encode helix command arg: {error}"))?;
                rendered.push_str("  ");
                rendered.push_str(&encoded);
                rendered.push_str(",\n");
            }
            rendered.push_str("]\n\n[language-server.octet-lsp]\ncommand = \"cargo\"\nargs = [\"octet\", \"lsp\"]\n");
            Ok(rendered)
        }
    }
}

pub fn build_document(editor: IdeEditor, profile: IdeProfile) -> Result<IdeConfigDocument, String> {
    let snippet = render_editor_snippet(editor, profile)?;
    Ok(IdeConfigDocument {
        schema: IDE_CONFIG_SCHEMA,
        editor: editor.as_str(),
        profile: profile.as_str(),
        config_format: editor.config_format(),
        target_path: editor.target_path(),
        override_command: override_command(profile),
        lsp_command: lsp_command(),
        snippet,
    })
}

pub fn render_output(args: &IdeConfigArgs) -> Result<String, String> {
    let document = build_document(args.editor, args.profile)?;
    match args.output_format {
        OutputFormat::Human => Ok(document.snippet),
        OutputFormat::Json => {
            let mut rendered = serde_json::to_string_pretty(&document)
                .map_err(|error| format!("serialize ide-config json: {error}"))?;
            rendered.push('\n');
            Ok(rendered)
        }
        OutputFormat::Sarif => {
            Err("`--output-format sarif` is not supported for `ide-config`; use `human` or `json`".to_owned())
        }
    }
}

pub fn run(args: &IdeConfigArgs) -> Result<i32, String> {
    let rendered = render_output(args)?;
    let mut stdout_lock = std::io::stdout().lock();
    stdout_lock
        .write_all(rendered.as_bytes())
        .map_err(|error| format!("write ide-config output: {error}"))?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn override_command_pins_profile_and_ansi_json_format() {
        assert_eq!(override_command(IdeProfile::DeterministicCore), vec![
            "cargo",
            "octet",
            "check",
            "--profile",
            "deterministic-core",
            "--message-format=json-diagnostic-rendered-ansi",
        ]);
    }

    #[test]
    fn json_editors_emit_valid_json_with_expected_paths() {
        for editor in [IdeEditor::RustAnalyzer, IdeEditor::Vscode, IdeEditor::Zed] {
            let snippet = render_editor_snippet(editor, IdeProfile::BoundedSystems).expect("snippet renders");
            let parsed: serde_json::Value = serde_json::from_str(&snippet).expect("snippet is valid json");
            let cmd = match editor {
                IdeEditor::RustAnalyzer => &parsed["check"]["overrideCommand"],
                IdeEditor::Vscode => &parsed["rust-analyzer.check.overrideCommand"],
                IdeEditor::Zed => &parsed["lsp"]["rust-analyzer"]["initialization_options"]["check"]["overrideCommand"],
                IdeEditor::Helix => unreachable!(),
            };
            assert_eq!(
                cmd,
                &serde_json::json!([
                    "cargo",
                    "octet",
                    "check",
                    "--profile",
                    "bounded-systems",
                    "--message-format=json-diagnostic-rendered-ansi",
                ])
            );
        }
    }

    #[test]
    fn helix_editor_emits_valid_toml() {
        let snippet = render_editor_snippet(IdeEditor::Helix, IdeProfile::Robust).expect("helix snippet renders");
        let parsed: toml::Value = toml::from_str(&snippet).expect("helix snippet is valid toml");
        let cmd = parsed
            .get("language-server")
            .and_then(|v| v.get("rust-analyzer"))
            .and_then(|v| v.get("config"))
            .and_then(|v| v.get("check"))
            .and_then(|v| v.get("overrideCommand"))
            .and_then(toml::Value::as_array)
            .expect("overrideCommand array");
        let strings: Vec<&str> = cmd.iter().filter_map(toml::Value::as_str).collect();
        assert_eq!(strings, vec![
            "cargo",
            "octet",
            "check",
            "--profile",
            "robust",
            "--message-format=json-diagnostic-rendered-ansi",
        ]);
    }

    #[test]
    fn json_output_format_emits_v1_schema() {
        let args = IdeConfigArgs {
            editor: IdeEditor::Zed,
            profile: IdeProfile::DeterministicCore,
            output_format: OutputFormat::Json,
        };
        let rendered = render_output(&args).expect("json renders");
        let parsed: serde_json::Value = serde_json::from_str(&rendered).expect("valid json");
        assert_eq!(parsed["schema"], IDE_CONFIG_SCHEMA);
        assert_eq!(parsed["editor"], "zed");
        assert_eq!(parsed["profile"], "deterministic-core");
        assert_eq!(parsed["config_format"], "json");
        assert_eq!(parsed["target_path"], ".zed/settings.json");
        let snippet = parsed["snippet"].as_str().expect("snippet string");
        let snippet_json: serde_json::Value = serde_json::from_str(snippet).expect("embedded snippet is valid json");
        assert_eq!(
            snippet_json["lsp"]["rust-analyzer"]["initialization_options"]["check"]["overrideCommand"][4],
            "deterministic-core"
        );
    }

    #[test]
    fn rejects_invalid_editor_and_profile() {
        assert!(IdeEditor::parse("neovim").is_err());
        assert!(IdeProfile::parse("relaxed").is_err());
    }

    #[test]
    fn cli_parses_check_message_format_split_and_equals_forms() {
        let formats = [
            ("human", CargoMessageFormat::Human, false),
            ("short", CargoMessageFormat::Short, false),
            ("json", CargoMessageFormat::Json, true),
            ("json-diagnostic-rendered-ansi", CargoMessageFormat::JsonDiagnosticRenderedAnsi, true),
            ("json-render-diagnostics", CargoMessageFormat::JsonRenderDiagnostics, true),
        ];

        for (raw, expected, is_json) in formats {
            let split_argv = [
                "cargo",
                "octet",
                "check",
                "--profile",
                "robust",
                "--message-format",
                raw,
            ]
            .into_iter()
            .map(std::ffi::OsString::from);
            let parsed_split = crate::cli::parse(split_argv).expect("split message-format parses");
            let crate::cli::CommandArgs::Check(check_split) = parsed_split else {
                panic!("expected Check command");
            };
            assert_eq!(check_split.message_format, Some(expected));
            assert_eq!(expected.is_json_passthrough(), is_json);

            let eq_flag = format!("--message-format={raw}");
            let eq_argv = ["cargo", "octet", "check", "--profile=robust", eq_flag.as_str()]
                .into_iter()
                .map(std::ffi::OsString::from);
            let parsed_eq = crate::cli::parse(eq_argv).expect("equals message-format parses");
            let crate::cli::CommandArgs::Check(check_eq) = parsed_eq else {
                panic!("expected Check command");
            };
            assert_eq!(check_eq.message_format, Some(expected));
        }

        let invalid = crate::cli::parse(
            ["cargo", "octet", "check", "--message-format=not-a-format"]
                .into_iter()
                .map(std::ffi::OsString::from),
        );
        assert!(invalid.is_err());
    }

    #[test]
    fn workspace_profile_omits_profile_flag_to_honor_consumer_dylint_toml() {
        assert_eq!(IdeProfile::parse("workspace").expect("workspace parses"), IdeProfile::Workspace);
        assert_eq!(override_command(IdeProfile::Workspace), vec![
            "cargo".to_owned(),
            "octet".to_owned(),
            "check".to_owned(),
            "--message-format=json-diagnostic-rendered-ansi".to_owned(),
        ]);
        let snippet = render_editor_snippet(IdeEditor::RustAnalyzer, IdeProfile::Workspace).expect("snippet renders");
        let parsed: serde_json::Value = serde_json::from_str(&snippet).expect("valid json");
        let cmd = parsed["check"]["overrideCommand"].as_array().expect("overrideCommand");
        assert!(!cmd.iter().any(|v| v == "--profile"), "workspace mode must omit --profile: {parsed:#}");
    }
}
